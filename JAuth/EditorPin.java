package JAuth;

import java.security.GeneralSecurityException;
import java.security.MessageDigest;
import java.security.SecureRandom;
import java.util.Arrays;
import java.util.Base64;
import javax.crypto.SecretKeyFactory;
import javax.crypto.spec.PBEKeySpec;

/** Verifier for the editor gate. File encryption uses its own key. */
final class EditorPin {
    private static final String PREFIX = "$jAuthX$pbkdf2-sha256$600000$";

    private static byte[] derive(char[] value, byte[] salt) throws GeneralSecurityException {
        PBEKeySpec spec = new PBEKeySpec(value,salt,600_000,256);
        try {
            return SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256").generateSecret(spec).getEncoded();
        } finally {
            spec.clearPassword();
        }
    }

    static boolean blank(char[] value) {
        for (char c : value) if (!Character.isWhitespace(c)) return false;
        return true;
    }

    static String create(char[] value) throws GeneralSecurityException {
        if (blank(value)) throw new IllegalArgumentException("Choose a PIN");
        byte[] salt = new byte[16];
        new SecureRandom().nextBytes(salt);
        Base64.Encoder encoder=Base64.getEncoder();
        return PREFIX+encoder.encodeToString(salt)+"$"+encoder.encodeToString(derive(value,salt));
    }

    static boolean matches(String saved,char[] input) throws GeneralSecurityException {
        // Older saves store the PIN itself inside the encrypted payload.
        if (!saved.startsWith(PREFIX)) {
            char[] legacy=saved.toCharArray();
            try { return Arrays.equals(legacy,input); }
            finally { Arrays.fill(legacy,'\0'); }
        }
        String[] parts=saved.substring(PREFIX.length()).split("\\$",-1);
        if (parts.length!=2) return false;
        try {
            byte[] salt=Base64.getDecoder().decode(parts[0]);
            byte[] expected=Base64.getDecoder().decode(parts[1]);
            return salt.length==16 && expected.length==32
                    && MessageDigest.isEqual(expected,derive(input,salt));
        } catch (IllegalArgumentException malformed) { return false; }
    }
}
