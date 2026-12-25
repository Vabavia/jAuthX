package JAuth;

import com.google.zxing.BarcodeFormat;
import com.google.zxing.common.BitMatrix;
import com.google.zxing.qrcode.QRCodeWriter;
import java.awt.datatransfer.*;
import java.awt.image.BufferedImage;
import java.nio.file.*;
import java.util.List;
import javax.imageio.ImageIO;

final class QrTest {
    private static BufferedImage screenshot(String payload,boolean dark) throws Exception {
        BitMatrix qr=new QRCodeWriter().encode(payload,BarcodeFormat.QR_CODE,256,256);
        BufferedImage img=new BufferedImage(1440,900,BufferedImage.TYPE_INT_RGB);
        for(int y=0;y<900;y++) for(int x=0;x<1440;x++) {
            boolean black=x>=900 && x<1156 && y>=224 && y<480 && qr.get(x-900,y-224);
            img.setRGB(x,y,black^dark ? 0 : 0xffffff);
        }
        return img;
    }

    static void run(AuthenticatorGUI ui,Path home) throws Exception {
        String secret=Base32String.encode(new byte[20]);
        String uri="otpauth://totp/alice%2Bwork%40example.org?issuer=Example%20Company&secret="+secret;
        BufferedImage image=screenshot(uri,false);
        Path file=home.resolve("mock.png");
        ImageIO.write(image,"png",file.toFile());
        QrAccount account=QrAccount.scan(QrAccount.file(file.toFile())).get(0);
        if (!account.name.equals("Example Company: alice+work@example.org") || !account.secret.equals(secret))
            throw new AssertionError("URI");
        Clipboard local=new Clipboard("test");
        for(DataFlavor flavor : new DataFlavor[]{DataFlavor.imageFlavor,DataFlavor.javaFileListFlavor}) {
            local.setContents(new Transferable() {
                public DataFlavor[] getTransferDataFlavors() { return new DataFlavor[]{flavor}; }
                public boolean isDataFlavorSupported(DataFlavor f) { return f.equals(flavor); }
                public Object getTransferData(DataFlavor f) {
                    return flavor.equals(DataFlavor.imageFlavor) ? image : List.of(file.toFile());
                }
            },null);
            if (!QrAccount.scan(QrAccount.clipboard(local.getContents(null))).get(0).secret.equals(secret))
                throw new AssertionError("Paste");
        }
        if (!QrAccount.scan(screenshot(uri,true)).get(0).name.equals(account.name)) throw new AssertionError("Dark");
        for (String invalid : List.of(uri+"&digits=8",uri+"&period=60",uri+"&algorithm=SHA256",
                uri.replace("totp","hotp"),uri+"&secret=A",uri.replace(secret,"01"),"https://example.org")) {
            try { QrAccount.parse(invalid); throw new AssertionError("Invalid setup accepted"); }
            catch (QrAccount.Problem expected) {}
        }
        try { QrAccount.scan(new BufferedImage(500,300,1)); throw new AssertionError("Blank image"); }
        catch (QrAccount.Problem expected) {}
        ui.qr.stage(account,account.name);
        if (!ui.fromEditor().entries.get(account.name)[0].equals(secret)) throw new AssertionError("Stage");
        try { ui.qr.stage(account,account.name); throw new AssertionError("Duplicate"); }
        catch (QrAccount.Problem expected) {}
    }
}
