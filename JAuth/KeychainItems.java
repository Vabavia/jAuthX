package JAuth;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Map;

/** One local generic password. No account names or secrets in searchable metadata. */
final class KeychainItems {
    interface Store {
        byte[] read(String service,String name) throws IOException;
        void write(String service,String name,byte[] data,boolean create) throws IOException;
        void remove(String service,String name) throws IOException;
    }

    static final String SERVICE="jAuthX", META="com.vabavia.jauthx";
    static final String OLD="accounts-v1", INDEX="index-v2", PENDING="pending-v2", CURRENT="accounts-v3";
    private final Store store;
    private byte[] lastRead;

    KeychainItems(Store store) { this.store=store; }

    private static String escape(String value) {
        return value.replace("\\","\\\\").replace("\r","\\r").replace("\n","\\n").replace("\0","\\0");
    }

    private static String field(String line,String label) throws IOException {
        if (!line.startsWith(label)) throw new IOException("Invalid jAuthX field");
        StringBuilder value=new StringBuilder();
        for (int i=label.length();i<line.length();i++) {
            char c=line.charAt(i);
            if (c=='\\') {
                if (++i==line.length()) throw new IOException("Incomplete escape");
                switch (line.charAt(i)) {
                    case 'r': c='\r'; break;
                    case 'n': c='\n'; break;
                    case '0': c='\0'; break;
                    case '\\': c='\\'; break;
                    default: throw new IOException("Invalid escape");
                }
            }
            value.append(c);
        }
        return value.toString();
    }

    static byte[] readable(byte[] bytes) throws IOException {
        Accounts accounts=new Accounts();
        String pin=accounts.decode(bytes);
        StringBuilder text=new StringBuilder("jAuthX/3");
        accounts.entries.forEach((name,row) -> text.append("\n\nAccount: ").append(escape(name))
                .append("\nSecret: ").append(escape(row[0]))
                .append("\nPrefix: ").append(escape(row[1]))
                .append("\nSuffix: ").append(escape(row[2])));
        text.append("\n\nFile PIN: ").append(escape(pin));
        return text.toString().getBytes(StandardCharsets.UTF_8);
    }

    static byte[] parse(byte[] text) throws IOException {
        String[] lines=StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(text)).toString()
                .replace("\r\n","\n").split("\n",-1);
        if (lines.length<8 || (lines.length-3)%5!=0 || !lines[0].equals("jAuthX/3")
                || !lines[lines.length-2].isEmpty()) throw new IOException("Invalid jAuthX record");
        Accounts accounts=new Accounts();
        for (int i=1;i<lines.length-2;i+=5) {
            if (!lines[i].isEmpty()) throw new IOException("Invalid account separator");
            accounts.add(field(lines[i+1],"Account: "),field(lines[i+2],"Secret: "),
                    field(lines[i+3],"Prefix: "),field(lines[i+4],"Suffix: "));
        }
        return accounts.encode(field(lines[lines.length-1],"File PIN: "));
    }

    private void commit(byte[] bytes,boolean create) throws IOException {
        byte[] text=readable(bytes);
        if (!Arrays.equals(parse(text),bytes)) throw new IOException("Cannot encode all accounts");
        store.write(META,CURRENT,text,create);
        if (!Arrays.equals(text,store.read(META,CURRENT))) throw new IOException("Keychain verification failed");
    }

    private byte[] migrate() throws IOException {
        if (store.read(META,PENDING)!=null) throw new IOException("Unfinished v2 update");
        byte[] index=store.read(META,INDEX);
        byte[] legacy=store.read(META,OLD);
        if (index==null && legacy==null) return null;
        Accounts accounts=new Accounts();
        byte[] bytes=legacy;
        if (index!=null) {
            String pin=accounts.decode(index);
            // The retained v1 backup may predate edits to individual accounts.
            for (Map.Entry<String,String[]> e : accounts.entries.entrySet()) {
                String name=e.getKey();
                byte[] secret=store.read(SERVICE,name);
                if (secret==null) throw new IOException("Missing Keychain account");
                e.getValue()[0]=StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(secret)).toString();
            }
            bytes=accounts.encode(pin);
        }
        commit(bytes,true);
        // The verified single item is authoritative even if cleanup is interrupted.
        if (index!=null) {
            for (String name : accounts.entries.keySet()) store.remove(SERVICE,name);
            store.remove(META,INDEX);
        }
        if (legacy!=null) store.remove(META,OLD);
        return bytes;
    }

    synchronized byte[] load() throws IOException {
        byte[] text=store.read(META,CURRENT);
        byte[] result=text==null ? migrate() : parse(text);
        if (result==null) throw new IOException("No Keychain records");
        lastRead=result.clone();
        return result;
    }

    synchronized void save(byte[] bytes,boolean switching) throws IOException {
        byte[] text=store.read(META,CURRENT);
        byte[] existing=text==null ? null : parse(text);
        if (switching) {
            if (existing==null) existing=migrate();
            if (existing!=null && !Arrays.equals(bytes,existing)) {
                Accounts old=new Accounts(), next=new Accounts();
                old.decode(existing);
                next.decode(bytes);
                if (!Arrays.equals(old.encode(""),next.encode(""))) throw new IOException("Different Keychain data");
            }
        } else if (lastRead==null || !Arrays.equals(existing,lastRead)) {
            throw new IOException("Keychain changed since opening");
        }
        if (!Arrays.equals(existing,bytes)) commit(bytes,existing==null);
        lastRead=bytes.clone();
    }
}
