package JAuth;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

/** Generic passwords contain only the user-visible secret. The protected index
 *  preserves order, the editor PIN and affixes, without a second copy of seeds. */
final class KeychainItems {
    interface Store {
        byte[] read(String service,String name) throws IOException;
        void write(String service,String name,byte[] data,boolean create) throws IOException;
        void remove(String service,String name) throws IOException;
    }

    static final String SERVICE="jAuthX", META="com.vabavia.jauthx";
    static final String OLD="accounts-v1", INDEX="index-v2", PENDING="pending-v2";
    private final Store store;
    private byte[] lastRead;

    KeychainItems(Store store) { this.store=store; }

    private static final class RecordSet {
        final Accounts data=new Accounts();
        final String pin;
        RecordSet(byte[] bytes) throws IOException {
            pin=data.decode(bytes);
            for (String name : data.entries.keySet())
                if (name.indexOf(0)>=0) throw new IOException("Invalid Keychain account name");
        }
        byte[] index() throws IOException {
            Accounts index=new Accounts();
            data.entries.forEach((name,value) -> index.add(name,"",value[1],value[2]));
            return index.encode(pin);
        }
        byte[] secret(String name) {
            String[] row=data.entries.get(name);
            return row==null ? null : row[0].getBytes(StandardCharsets.UTF_8);
        }
    }

    private byte[] assemble(byte[] index) throws IOException {
        RecordSet set=new RecordSet(index);
        for (Map.Entry<String,String[]> e : set.data.entries.entrySet()) {
            byte[] secret=store.read(SERVICE,e.getKey());
            if (secret==null) throw new IOException("Missing Keychain account");
            e.getValue()[0]=new String(secret,StandardCharsets.UTF_8);
        }
        return set.data.encode(set.pin);
    }

    private void put(String service,String name,byte[] value,boolean create) throws IOException {
        store.write(service,name,value,create);
        if (!Arrays.equals(value,store.read(service,name))) throw new IOException("Keychain verification failed");
    }

    // Initial migration never replaces another item's contents. A retry can
    // reuse identical entries left by an interruption before the index commit.
    private void install(byte[] bytes) throws IOException {
        RecordSet set=new RecordSet(bytes);
        for (String name : set.data.entries.keySet()) {
            byte[] present=store.read(SERVICE,name);
            if (present!=null && !Arrays.equals(present,set.secret(name)))
                throw new IOException("Existing Keychain account differs");
        }
        for (String name : set.data.entries.keySet())
            if (store.read(SERVICE,name)==null) put(SERVICE,name,set.secret(name),true);
        byte[] index=set.index();
        if (!Arrays.equals(assemble(index),bytes)) throw new IOException("Incomplete migration");
        put(META,INDEX,index,true);
    }

    synchronized byte[] load() throws IOException {
        recover();
        byte[] index=store.read(META,INDEX);
        if (index==null) {
            byte[] legacy=store.read(META,OLD);
            if (legacy==null) throw new IOException("No Keychain records");
            install(legacy);
            index=store.read(META,INDEX);
        }
        byte[] result=assemble(index);
        lastRead=result.clone();
        return result;
    }

    synchronized void save(byte[] bytes,boolean switching) throws IOException {
        recover();
        byte[] index=store.read(META,INDEX);
        if (switching) {
            byte[] existing=index==null ? store.read(META,OLD) : assemble(index);
            if (existing!=null && !Arrays.equals(bytes,existing)) {
                RecordSet previous=new RecordSet(existing), incoming=new RecordSet(bytes);
                // A file-mode PIN change must not conflict with otherwise identical accounts.
                if (!Arrays.equals(previous.data.encode(""),incoming.data.encode("")))
                    throw new IOException("Different Keychain data");
                if (index!=null) put(META,INDEX,incoming.index(),false);
            }
            if (index==null) install(bytes);
        } else {
            if (index==null || lastRead==null || !Arrays.equals(lastRead,assemble(index)))
                throw new IOException("Keychain changed since opening");
            if (Arrays.equals(bytes,lastRead)) return;
            RecordSet old=new RecordSet(lastRead), next=new RecordSet(bytes);
            for (String name : next.data.entries.keySet())
                if (!old.data.entries.containsKey(name) && store.read(SERVICE,name)!=null)
                    throw new IOException("Keychain name already in use");
            // Journal only during a multi-item update. Never put secrets on disk.
            ByteArrayOutputStream buf=new ByteArrayOutputStream();
            try (DataOutputStream journal=new DataOutputStream(buf)) {
                journal.writeInt(lastRead.length);
                journal.write(lastRead);
                journal.write(bytes);
            }
            put(META,PENDING,buf.toByteArray(),true);
            recover();
        }
        lastRead=bytes.clone();
    }

    // Resume an interrupted save. Never overwrite an unrelated value.
    private void recover() throws IOException {
        byte[] pending=store.read(META,PENDING);
        if (pending==null) return;
        DataInputStream in=new DataInputStream(new ByteArrayInputStream(pending));
        int size=in.readInt();
        if (size<=0 || size>=in.available()) throw new IOException("Invalid Keychain journal");
        RecordSet old=new RecordSet(in.readNBytes(size));
        byte[] bytes=in.readAllBytes();
        RecordSet next=new RecordSet(bytes);
        byte[] index=store.read(META,INDEX);
        if (!Arrays.equals(index,old.index()) && !Arrays.equals(index,next.index()))
            throw new IOException("Unexpected Keychain index");
        for (String name : next.data.entries.keySet()) {
            byte[] current=store.read(SERVICE,name), wanted=next.secret(name);
            if (Arrays.equals(current,wanted)) continue;
            if (!Arrays.equals(current,old.secret(name))) throw new IOException("Keychain entry changed");
            put(SERVICE,name,wanted,current==null);
        }
        if (!Arrays.equals(index,next.index())) put(META,INDEX,next.index(),false);
        if (!Arrays.equals(assemble(store.read(META,INDEX)),bytes)) throw new IOException("Incomplete save");
        for (String name : old.data.entries.keySet()) {
            if (next.data.entries.containsKey(name)) continue;
            byte[] current=store.read(SERVICE,name);
            if (current==null) continue;
            if (!Arrays.equals(current,old.secret(name))) throw new IOException("Keychain entry changed");
            store.remove(SERVICE,name);
        }
        store.remove(META,PENDING);
    }
}
