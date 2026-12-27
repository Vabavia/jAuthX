package JAuth;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.util.*;

/** The optional Mac integration run uses disposable service names, never live accounts. */
public final class KeychainItemsTest {
    static final String META=KeychainItems.META, SERVICE=KeychainItems.SERVICE;
    static final String OLD=KeychainItems.OLD, INDEX=KeychainItems.INDEX;

    static final class TestStore implements KeychainItems.Store, AutoCloseable {
        final Map<List<String>,byte[]> entries=new LinkedHashMap<>();
        final String prefix="jAuthX-test-"+UUID.randomUUID()+".";
        final boolean real;
        String failAt;
        int reads,individual;

        TestStore(boolean real) { this.real=real; }
        public byte[] read(String service,String name) throws IOException {
            reads++;
            if (service.equals(SERVICE)) individual++;
            return real ? Keychain.nativeStore.read(prefix+service,name) : entries.get(List.of(service,name));
        }
        public void write(String service,String name,byte[] data,boolean create) throws IOException {
            if (name.equals(failAt)) throw new IOException("Simulated interruption");
            if (create!=(read(service,name)==null)) throw new AssertionError("Incorrect create or update");
            if (real) Keychain.nativeStore.write(prefix+service,name,data,create);
            entries.put(List.of(service,name),data.clone());
        }
        public void remove(String service,String name) throws IOException {
            if (real) Keychain.nativeStore.remove(prefix+service,name);
            entries.remove(List.of(service,name));
            if (read(service,name)!=null) throw new AssertionError("Undeleted item");
        }
        public void close() throws IOException {
            for (List<String> entry : new ArrayList<>(entries.keySet())) remove(entry.get(0),entry.get(1));
        }
    }

    private static void verify(boolean ok) {
        if (!ok) throw new AssertionError();
    }
    interface Operation { void run() throws IOException; }
    static void mustFail(Operation action) throws IOException {
        try { action.run(); } catch (IOException expected) { return; }
        throw new AssertionError("Expected a storage error");
    }

    public static void main(String[] args) throws Exception {
        boolean real=args.length==1 && "--native".equals(args[0]);
        if (real && !Keychain.available) throw new AssertionError("Missing Keychain bridge");
        Accounts old=new Accounts();
        String name="Тест 🗝", seed="JBSWY3DPEHPK3PXP";
        old.add(name,seed,"плюс+","*");
        old.add("Other","AAAAAAAAAAAAAAAA","","");
        byte[] original=old.encode("test-pin");
        String current=KeychainItems.CURRENT;
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            Accounts stale=new Accounts();
            stale.add(name,"BBBBBBBBBBBBBBBB","","");
            db.write(META,OLD,stale.encode("stale"),true);
            Accounts index=new Accounts();
            old.entries.forEach((key,row) -> index.add(key,"",row[1],row[2]));
            db.write(META,INDEX,index.encode("test-pin"),true);
            mustFail(items::load);
            verify(db.entries.size()==2);
            for (Map.Entry<String,String[]> e : old.entries.entrySet())
                db.write(SERVICE,e.getKey(),e.getValue()[0].getBytes(StandardCharsets.UTF_8),true);
            db.failAt=current;
            mustFail(items::load);
            verify(db.entries.size()==4);
            db.failAt=null;
            verify(Arrays.equals(original,items.load()));
            verify(db.entries.size()==1);
            String text=new String(db.read(META,current),StandardCharsets.UTF_8);
            verify(text.startsWith("jAuthX/3") && text.contains("Account: "+name) && text.contains("Secret: "+seed));
            db.reads=db.individual=0;
            verify(Arrays.equals(original,new KeychainItems(db).load()));
            verify(db.reads==1 && db.individual==0);
            items.save(old.encode("different-pin"),true);
            Accounts changed=new Accounts();
            changed.add(name,"BBBBBBBBBBBBBBBB","after\\\r\n+","new\0");
            byte[] edited=changed.encode("new-pin");
            mustFail(() -> items.save(edited,true));
            items.save(edited,false);
            verify(Arrays.equals(edited,new KeychainItems(db).load()) && db.entries.size()==1);
        }
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            db.write(META,OLD,original,true);
            verify(Arrays.equals(original,items.load()) && db.entries.size()==1);
        }
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            items.save(original,true);
            verify(Arrays.equals(original,items.load()) && db.entries.size()==1);
            db.write(META,current,new byte[]{1},false);
            mustFail(items::load);
            mustFail(() -> items.save(original,false));
        }
        System.out.println("PASS");
    }
}
