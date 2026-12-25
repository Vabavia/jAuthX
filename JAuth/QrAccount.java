package JAuth;

import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.multi.qrcode.QRCodeMultiReader;
import com.google.zxing.qrcode.QRCodeReader;
import java.awt.*;
import java.awt.datatransfer.*;
import java.awt.image.BufferedImage;
import java.io.*;
import java.net.URI;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.*;
import java.util.List;
import javax.imageio.*;
import javax.imageio.stream.MemoryCacheImageInputStream;

final class QrAccount {
    final String name, secret;
    private QrAccount(String name, String secret) { this.name = name; this.secret = secret; }

    static final class Problem extends Exception {
        Problem(String message) { super(message); }
    }

    static QrAccount parse(String text) throws Problem {
        if (text.regionMatches(true,0,"otpauth-migration:",0,18))
            throw new Problem("Google Authenticator transfer codes are not supported. Use a single setup QR.");
        try {
            URI uri = URI.create(text);
            if (!"otpauth".equalsIgnoreCase(uri.getScheme()) || !"totp".equalsIgnoreCase(uri.getRawAuthority()))
                throw new Problem("Expected a time-based authenticator setup QR (otpauth TOTP).");
            if (uri.getRawFragment()!=null || uri.getRawQuery()==null || !uri.getRawPath().startsWith("/"))
                throw new IllegalArgumentException();
            Map<String,String> params = new HashMap<>();
            for (String pair : uri.getRawQuery().split("&")) {
                String[] parts = pair.split("=",2);
                String key = URLDecoder.decode(parts[0],StandardCharsets.UTF_8).toLowerCase(Locale.ROOT);
                if (params.putIfAbsent(key,URLDecoder.decode(parts[1],StandardCharsets.UTF_8))!=null)
                    throw new IllegalArgumentException();
            }
            if (!"SHA1".equalsIgnoreCase(params.getOrDefault("algorithm","SHA1"))
                    || !"6".equals(params.getOrDefault("digits","6"))
                    || !"30".equals(params.getOrDefault("period","30")))
                throw new Problem("Only SHA1, 6 digits and 30-second intervals are supported.");
            String raw = params.get("secret").replace(" ","").toUpperCase(Locale.ROOT);
            if (!raw.matches("[A-Z2-7]+={0,6}") || (raw.contains("=") && raw.length()%8!=0))
                throw new IllegalArgumentException();
            String secret = raw.replace("=","");
            if (!Base32String.encode(Base32String.decode(secret)).equals(secret)) throw new IllegalArgumentException();
            String name = uri.getPath().substring(1).strip();
            String issuer = params.getOrDefault("issuer","").strip();
            if (!issuer.isEmpty() && !name.startsWith(issuer+":") && !name.equals(issuer))
                name = name.isEmpty() ? issuer : issuer+": "+name;
            if (name.isBlank()) name="Account";
            if (name.length()>256 || name.codePoints().anyMatch(Character::isISOControl))
                throw new IllegalArgumentException();
            return new QrAccount(name,secret);
        } catch (Problem e) { throw e; }
        catch (Exception e) { throw new Problem("Invalid authenticator QR or Base32 secret."); }
    }

    private static void dimensions(int w,int h) throws Problem {
        if (w<=0 || h<=0 || w>16384 || h>16384 || (long)w*h>36000000)
            throw new Problem("Crop the screenshot around the QR code and try again.");
    }

    static BufferedImage file(File file) throws Exception {
        if (!file.isFile() || file.length()>48L*1024*1024)
            throw new Problem("Select a screenshot smaller than 48 MB.");
        try (InputStream stream = new BufferedInputStream(new FileInputStream(file));
             MemoryCacheImageInputStream in = new MemoryCacheImageInputStream(stream)) {
            Iterator<ImageReader> readers = ImageIO.getImageReaders(in);
            if (!readers.hasNext()) throw new Problem("Cannot read this image. Try PNG or JPEG.");
            ImageReader reader = readers.next();
            try {
                reader.setInput(in,true,true);
                dimensions(reader.getWidth(0),reader.getHeight(0));
                return reader.read(0);
            } finally { reader.dispose(); }
        }
    }

    static BufferedImage clipboard(Transferable input) throws Exception {
        if (input!=null && input.isDataFlavorSupported(DataFlavor.imageFlavor)) {
            Image image = (Image)input.getTransferData(DataFlavor.imageFlavor);
            if (image instanceof BufferedImage) return (BufferedImage) image;
            int w=image.getWidth(null), h=image.getHeight(null);
            dimensions(w,h);
            BufferedImage result = new BufferedImage(w,h,BufferedImage.TYPE_INT_RGB);
            Graphics2D g=result.createGraphics();
            try {
                if (!g.drawImage(image,0,0,Color.WHITE,null)) throw new IOException();
            } finally { g.dispose(); }
            return result;
        }
        if (input!=null && input.isDataFlavorSupported(DataFlavor.javaFileListFlavor)) {
            List<?> files=(List<?>)input.getTransferData(DataFlavor.javaFileListFlavor);
            if (files.size()==1) return file((File)files.get(0));
        }
        throw new Problem("Copy a screenshot or one image file first.");
    }

    static List<QrAccount> scan(BufferedImage image) throws Problem {
        int w=image.getWidth(),h=image.getHeight();
        dimensions(w,h);
        int[] pixels=new int[w];
        byte[] gray=new byte[w*h];
        for(int y=0;y<h;y++) {
            image.getRGB(0,y,w,1,pixels,0,w);
            for(int x=0;x<w;x++) {
                int p=pixels[x], a=p>>>24;
                int l=((p>>16&255)+2*(p>>8&255)+(p&255))/4;
                gray[y*w+x]=(byte)(255-(255-l)*a/255);
            }
        }
        LuminanceSource src=new PlanarYUVLuminanceSource(gray,w,h,0,0,w,h,false);
        Map<DecodeHintType,Object> hints=Map.of(DecodeHintType.TRY_HARDER,Boolean.TRUE);
        Map<String,QrAccount> accounts=new LinkedHashMap<>();
        Problem error=new Problem("No QR detected. Try cropping the screenshot around the code.");
        for (LuminanceSource source : new LuminanceSource[]{src,src.invert()}) {
            BinaryBitmap bitmap=new BinaryBitmap(new HybridBinarizer(source));
            Result[] results;
            try {
                results=new QRCodeMultiReader().decodeMultiple(bitmap,hints);
            } catch (NotFoundException e) { results=new Result[0]; }
            if (results.length==0) {
                try { results=new Result[]{new QRCodeReader().decode(bitmap,hints)}; }
                catch (ReaderException e) { continue; }
            }
            for (Result result : results) {
                try {
                    QrAccount account=parse(result.getText());
                    accounts.putIfAbsent(account.secret,account);
                } catch (Problem e) { error=e; }
            }
            if (!accounts.isEmpty()) break;
        }
        if (accounts.isEmpty()) throw error;
        return new ArrayList<>(accounts.values());
    }
}
