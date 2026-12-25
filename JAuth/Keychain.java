package JAuth;

import java.io.*;
import java.nio.file.*;
import java.util.Arrays;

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

    private static native byte[] readItem() throws IOException;
    private static native void writeItem(byte[] bytes, boolean create) throws IOException;

    static byte[] load() throws IOException {
        if (!available) throw new IOException("Keychain unavailable");
        return readItem();
    }

    static void save(byte[] data, boolean create) throws IOException {
        if (!available) throw new IOException("Keychain unavailable");
        writeItem(data,create);
        if (!Arrays.equals(data,load())) throw new IOException("Keychain verification failed");
    }
}
