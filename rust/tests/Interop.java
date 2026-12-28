package JAuth;

import java.awt.image.BufferedImage;
import java.nio.file.*;
import javax.imageio.ImageIO;
import com.google.zxing.BarcodeFormat;
import com.google.zxing.qrcode.QRCodeWriter;

// Run only against a fresh temporary folder. No real profiles are opened.
public final class Interop {
    public static void main(String[] args) throws Exception {
        var dir=Path.of(args[0]);
        char[] password="демо пароль 42".toCharArray();
        var original=new Accounts();
        original.add("Тест 🗝","GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ","a\0+","\\\n*");
        if(args[1].equals("create")){
            original.exportTo(dir.resolve("java.jauthx"),password);
            Files.write(dir.resolve("java-v3.txt"),
                    KeychainItems.readable(original.encode(EditorPin.create("1234".toCharArray()))),
                    StandardOpenOption.CREATE_NEW);
            Files.write(dir.resolve("java-legacy.txt"),
                    KeychainItems.readable(original.encode("0001")), StandardOpenOption.CREATE_NEW);
            var code=new QRCodeWriter().encode("otpauth://totp/demo?secret=JBSWY3DPEHPK3PXP",BarcodeFormat.QR_CODE,250,250);
            for (int i=0;i<2;i++) {
                var image=new BufferedImage(900,500,BufferedImage.TYPE_INT_RGB);
                for(int y=0;y<500;y++) for(int x=0;x<900;x++){
                    boolean black=x>=500&&x<750&&y>=120&&y<370&&code.get(x-500,y-120);
                    image.setRGB(x,y,black^(i==1)?0:0xffffff);
                }
                ImageIO.write(image,"png",dir.resolve("qr"+i+".png").toFile());
            }
        }else if(args[1].equals("check")){
            var restored=Accounts.importFrom(dir.resolve("rust.jauthx"),password);
            if(!java.util.Arrays.equals(original.encode(""),restored.encode(""))) throw new AssertionError();
            var keychain=new Accounts();
            String verifier=keychain.decode(KeychainItems.parse(Files.readAllBytes(dir.resolve("rust-v3.txt"))));
            if(!java.util.Arrays.equals(original.encode(""),keychain.encode("")))
                throw new AssertionError("Keychain accounts differ");
            if(!verifier.startsWith("$jAuthX$pbkdf2-sha256$600000$") ||
                    !EditorPin.matches(verifier,"1234".toCharArray()) ||
                    EditorPin.matches(verifier,"1235".toCharArray()))
                throw new AssertionError("Keychain PIN verifier mismatch");
            System.out.println("Rust to Java transfer, Keychain v3 and PIN OK");
        }else throw new IllegalArgumentException("Expected create or check");
    }
}
