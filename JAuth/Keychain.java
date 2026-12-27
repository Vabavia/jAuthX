package JAuth;

import java.io.*;
import java.nio.file.*;

final class Keychain {
    static final boolean available;
    static {
        boolean loaded = false;
        if (System.getProperty("os.name").startsWith("Mac") && System.getenv("JAUTH_HOME") == null) {
            try {
                Path jar = Paths.get(Keychain.class.getProtectionDomain().getCodeSource().getLocation().toURI());
                System.load(jar.resolveSibling("libJAuthKeychain.dylib").toString());
                loaded = true;
            } catch (Exception | LinkageError ignored) { }
        }
        available = loaded;
    }

    private static native byte[] readItem(String service, String account) throws IOException;
    static native boolean authorizeEditor() throws IOException;
    private static native void writeItem(String service, String account, byte[] bytes, boolean create) throws IOException;
    private static native void deleteItem(String service, String account) throws IOException;

    static final KeychainItems.Store nativeStore = new KeychainItems.Store() {
        public byte[] read(String service,String name) throws IOException { return readItem(service,name); }
        public void write(String service,String name,byte[] data,boolean create) throws IOException {
            writeItem(service,name,data,create);
        }
        public void remove(String service,String name) throws IOException { deleteItem(service,name); }
    };
    private static final KeychainItems items = new KeychainItems(nativeStore);

    static byte[] load() throws IOException {
        if (!available) throw new IOException("Keychain unavailable");
        return items.load();
    }

    static void save(byte[] data, boolean create) throws IOException {
        if (!available) throw new IOException("Keychain unavailable");
        items.save(data,create);
    }
}
