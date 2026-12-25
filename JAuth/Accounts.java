package JAuth;

import java.io.*;
import java.nio.ByteBuffer;
import java.nio.file.*;
import java.security.SecureRandom;
import java.util.*;
import javax.crypto.*;
import javax.crypto.spec.*;

final class Accounts {
    final Map<String,String[]> entries = new LinkedHashMap<>();

    void add(String name, String secret, String prefix, String suffix) {
        if (name.isBlank() || entries.size() >= 500 || entries.putIfAbsent(name,
                new String[]{secret, prefix, suffix}) != null)
            throw new IllegalArgumentException("Use distinct, non-empty account names (up to 500).");
    }

    byte[] encode(String pin) throws IOException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream();
        try (DataOutputStream out = new DataOutputStream(bytes)) {
            out.writeUTF("jAuthX/1");
            out.writeUTF(pin);
            out.writeInt(entries.size());
            for (Map.Entry<String,String[]> e : entries.entrySet()) {
                out.writeUTF(e.getKey());
                for (String value : e.getValue()) out.writeUTF(value);
            }
        }
        return bytes.toByteArray();
    }

    String decode(byte[] bytes) throws IOException {
        try (DataInputStream in = new DataInputStream(new ByteArrayInputStream(bytes))) {
            if (!"jAuthX/1".equals(in.readUTF())) throw new IOException();
            String pin = in.readUTF();
            int count = in.readInt();
            if (count < 1 || count > 500) throw new IOException();
            for (int i = 0; i < count; i++)
                add(in.readUTF(), in.readUTF(), in.readUTF(), in.readUTF());
            if (in.read() != -1) throw new IOException();
            return pin;
        }
    }

    private static Cipher cipher(int mode, char[] password, byte[] header) throws Exception {
        PBEKeySpec spec = new PBEKeySpec(password, Arrays.copyOfRange(header,4,20),600000,256);
        try {
            byte[] raw = SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).getEncoded();
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            try {
                c.init(mode,new SecretKeySpec(raw,"AES"),new GCMParameterSpec(128,header,20,12));
                c.updateAAD(header);
                return c;
            } finally { Arrays.fill(raw,(byte)0); }
        } finally { spec.clearPassword(); }
    }

    void exportTo(Path path, char[] password) throws Exception {
        if (password.length < 12) throw new IllegalArgumentException("Use at least 12 characters.");
        byte[] header = new byte[32];
        new SecureRandom().nextBytes(header);
        ByteBuffer.wrap(header).putInt(0x4a415801);
        byte[] data = cipher(Cipher.ENCRYPT_MODE,password,header).doFinal(encode(""));
        if (data.length > 8*1024*1024-32) throw new IOException();
        Files.write(path,ByteBuffer.allocate(32+data.length).put(header).put(data).array(),
                StandardOpenOption.CREATE_NEW);
    }

    static Accounts importFrom(Path path, char[] password) throws Exception {
        byte[] data;
        try (InputStream in = Files.newInputStream(path)) { data = in.readNBytes(8*1024*1024+1); }
        if (data.length < 48 || data.length > 8*1024*1024 || ByteBuffer.wrap(data).getInt()!=0x4a415801)
            throw new IOException();
        Accounts result = new Accounts();
        result.decode(cipher(Cipher.DECRYPT_MODE,password,Arrays.copyOf(data,32)).doFinal(data,32,data.length-32));
        return result;
    }
}
