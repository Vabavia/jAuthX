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

        TestStore(boolean real) { this.real=real; }
        public byte[] read(String service,String name) throws IOException {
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
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            db.write(META,OLD,original,true);
            db.failAt="Other";
            mustFail(items::load);
            verify(db.read(META,INDEX)==null && Arrays.equals(original,db.read(META,OLD)));
            db.failAt=null;
            verify(Arrays.equals(original,items.load()));
            verify(Arrays.equals(seed.getBytes(StandardCharsets.UTF_8),db.read(SERVICE,name)));
            verify(!new String(db.read(META,INDEX),StandardCharsets.ISO_8859_1).contains(seed));
            verify(Arrays.equals(original,new KeychainItems(db).load()));
            items.save(original,true);
            byte[] pinOnly=old.encode("different-pin");
            items.save(pinOnly,true);
            verify(Arrays.equals(pinOnly,items.load()));
            verify(Arrays.equals(seed.getBytes(StandardCharsets.UTF_8),db.read(SERVICE,name)));
            items.save(original,true);
            Accounts changed=new Accounts();
            changed.add(name,"BBBBBBBBBBBBBBBB","after","new");
            changed.add("Renamed","AAAAAAAAAAAAAAAA","","");
            byte[] edited=changed.encode("new-pin");
            mustFail(() -> items.save(edited,true));
            db.failAt="Renamed";
            mustFail(() -> items.save(edited,false));
            db.failAt=null;
            verify(Arrays.equals(edited,new KeychainItems(db).load()));
            verify(db.read(SERVICE,"Other")==null && db.read(META,KeychainItems.PENDING)==null);
            verify(Arrays.equals(db.read(META,OLD),original));
            mustFail(() -> items.save(original,false));
            db.remove(SERVICE,name);
            mustFail(items::load);
        }
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            db.write(META,OLD,original,true);
            db.write(SERVICE,"Other",new byte[]{1},true);
            mustFail(items::load);
            verify(db.read(META,INDEX)==null && db.read(SERVICE,name)==null);
            verify(Arrays.equals(db.read(SERVICE,"Other"),new byte[]{1}));
        }
        try (TestStore db=new TestStore(real)) {
            KeychainItems items=new KeychainItems(db);
            items.save(original,true);
            verify(Arrays.equals(original,items.load()) && db.read(META,OLD)==null);
        }
        System.out.println("PASS");
    }
}
