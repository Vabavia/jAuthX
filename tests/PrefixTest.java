package JAuth;

import javax.swing.*;
import javax.swing.text.Document;
import java.awt.*;
import java.awt.image.BufferedImage;
import java.nio.file.*;

public final class PrefixTest {
    static JTextField prefix(JPanel row) {
        JTextField field = (JTextField) row.getComponent(2);
        if (!"pin".equals(field.getDocument().getProperty(Document.TitleProperty))
                || !field.isShowing() || field.getWidth() <= 0) throw new AssertionError("Missing prefix");
        return field;
    }

    static Rectangle ink(JLabel label,String text) {
        String old=label.getText();
        label.setText(text);
        BufferedImage pixels=new BufferedImage(label.getWidth(),label.getHeight(),BufferedImage.TYPE_INT_ARGB);
        Graphics2D g=pixels.createGraphics();
        label.printAll(g);
        g.dispose();
        label.setText(old);
        Rectangle bounds=new Rectangle(0,0,-1,-1);
        for(int y=0;y<pixels.getHeight();y++) for(int x=0;x<pixels.getWidth();x++)
            if ((pixels.getRGB(x,y)>>>24)>=128) bounds.add(new Rectangle(x,y,1,1));
        bounds.translate(label.getX(),label.getY());
        return bounds;
    }

    static void checkHover(AuthenticatorGUI ui, String toggle) {
        int count=0;
        for (Component c : ui.getComponents()) {
            if (c!=ui.editButton && c!=ui.nextButton &&
                    !(c instanceof JLabel && ((JLabel)c).getText().startsWith(toggle))) continue;
            for (int id : new int[]{java.awt.event.MouseEvent.MOUSE_ENTERED,java.awt.event.MouseEvent.MOUSE_EXITED}) {
                c.dispatchEvent(new java.awt.event.MouseEvent(c,id,0,0,1,1,0,false));
                int gray=id==java.awt.event.MouseEvent.MOUSE_ENTERED ? 180 : 150;
                if (!c.getForeground().equals(new Color(gray,gray,gray))) throw new AssertionError("Hover "+toggle);
            }
            count++;
        }
        if (count!=3) throw new AssertionError("Missing controls");
    }

    static void checkPin(JFrame dialog,JPasswordField field,int width,int height) {
        Component logo=((BorderLayout)dialog.getContentPane().getLayout()).getLayoutComponent(BorderLayout.EAST);
        System.out.println("PIN "+dialog.getSize()+" field "+field.getSize()+" logo "+logo.getSize());
        if (dialog.getWidth()!=width || dialog.getHeight()!=height || field.getHeight()<16
                || !logo.isShowing() || logo.getHeight()<25 || dialog.getIconImage()==null)
            throw new AssertionError("PIN layout");
    }

    static AuthenticatorGUI open() {
        Font font;
        try (java.io.InputStream in = PrefixTest.class.getResourceAsStream("/JAuth/fonts/digital.ttf")) {
            font=Font.createFont(Font.TRUETYPE_FONT,in);
        } catch (Exception e) { throw new AssertionError(e); }
        BufferedImage lcd;
        try { lcd=javax.imageio.ImageIO.read(PrefixTest.class.getResource("/JAuth/logo/lcd3.png")); }
        catch (Exception e) { throw new AssertionError(e); }
        AuthenticatorGUI ui = new AuthenticatorGUI(lcd,font);
        if (ui.firstFrame.isShowing()) checkPin(ui.firstFrame,ui.newPass,205,80);
        ui.firstFrame.dispose();
        ui.showEditWindow();
        return ui;
    }

    public static void main(String[] args) throws Exception {
        Path home = Paths.get(System.getenv("JAUTH_HOME")).toRealPath();
        if (!home.equals(Paths.get(System.getProperty("user.home")).toRealPath())
                || !home.getFileName().toString().startsWith("prefix-test-")
                || Files.exists(home.resolve("JAuthX_KS")) || Files.exists(home.resolve("JAuthX_Save")))
            throw new IllegalArgumentException("Use a fresh prefix-test- directory for JAUTH_HOME and user.home");
        try {
            SwingUtilities.invokeAndWait(() -> {
                AuthenticatorGUI ui = open();
                ui.password = "test";
                prefix(ui.providerSecretPanels.get(0)).setText("01");
                ui.addRow();
                ui.editWindow.validate();
                JPanel added = ui.providerSecretPanels.get(1);
                JPanel first=ui.providerSecretPanels.get(0);
                JPanel headings=(JPanel)ui.table.getComponent(0);
                for (int col=0;col<4;col++)
                    ((JTextField)added.getComponent(col)).setText("W".repeat(200));
                ui.editWindow.validate();
                for (int col=0;col<4;col++) {
                    Rectangle bounds=added.getComponent(col).getBounds();
                    if (bounds.width<=0 || !bounds.equals(first.getComponent(col).getBounds())
                            || !bounds.equals(headings.getComponent(col).getBounds()))
                        throw new AssertionError("Misaligned editor column "+col);
                    if (((JTextField)added.getComponent(col)).getText().length()!=200)
                        throw new AssertionError("Truncated field");
                }
                ((JTextField) added.getComponent(0)).setText("Example");
                ((JTextField) added.getComponent(1)).setText("AAAAAAAAAAAAAAAA");
                prefix(added).setText("002");
                ((JTextField)added.getComponent(3)).setText("+*end");
                if (!ui.save()) throw new AssertionError();
                ui.editWindow.dispose();
                AuthenticatorGUI restored = open();
                if (!"01".equals(prefix(restored.providerSecretPanels.get(0)).getText())
                        || !"002".equals(prefix(restored.providerSecretPanels.get(1)).getText()))
                    throw new AssertionError("Incorrect prefixes after reload");
                if (!"002123456+*end".equals(restored.vault.formatted("Example","123456")))
                    throw new AssertionError("Copy order");
                if (restored.vault.code("Example").length()!=6) throw new AssertionError("Missing TOTP");
                restored.editWindow.dispose();
                JFrame host = new JFrame();
                host.setUndecorated(true);
                host.setResizable(false);
                host.add(restored);
                host.pack();
                host.setVisible(true);
                double dpiScale=host.getGraphicsConfiguration().getDefaultTransform().getScaleX();
                System.out.println("Java screen scale "+dpiScale+"; compact device pixels "+
                        Math.round(host.getWidth()*dpiScale)+" x "+Math.round(host.getHeight()*dpiScale));
                restored.editPasswordCheck();
                checkPin(restored.frame,restored.pass,250,80);
                restored.frame.dispose();
                restored.setZoom(150,false);
                restored.editPasswordCheck();
                checkPin(restored.frame,restored.pass,375,120);
                if (restored.pass.getWidth()<180 || restored.pass.getHeight()!=32)
                    throw new AssertionError("Enter PIN field dimensions");
                JButton enter=restored.frame.getRootPane().getDefaultButton();
                if (enter.getX()<=restored.pass.getX()+restored.pass.getWidth() || enter.getHeight()!=restored.pass.getHeight())
                    throw new AssertionError("Enter button placement");
                Container pin=restored.frame.getContentPane();
                BufferedImage shot=new BufferedImage(pin.getWidth(),pin.getHeight(),BufferedImage.TYPE_INT_RGB);
                Graphics2D pg=shot.createGraphics();
                pin.printAll(pg); pg.dispose();
                try { javax.imageio.ImageIO.write(shot,"PNG",home.resolve("pin150.png").toFile()); }
                catch (java.io.IOException e) { throw new AssertionError(e); }
                restored.frame.dispose();
                restored.setZoom(156,false);
                restored.editPasswordCheck();
                checkPin(restored.frame,restored.pass,390,125);
                restored.frame.dispose();
                restored.setZoom(100,false);
                if (!host.getSize().equals(new Dimension(233,80))) throw new AssertionError(host.getSize());
                restored.vault.toggle();
                checkHover(restored,"Hide");
                JScrollPane scroll=(JScrollPane)host.getContentPane().getComponent(1);
                JPanel rows=(JPanel)scroll.getViewport().getView();
                JButton select=(JButton)((JPanel)rows.getComponent(1)).getComponent(1);
                restored.shownextcode=true;
                select.doClick(0);
                if (!"Example".equals(restored.currentProvider) || restored.shownextcode ||
                        !restored.codeField.getText().matches("[0-9]{3} [0-9]{3}") || select.isEnabled())
                    throw new AssertionError("Select main account");
                restored.vault.toggle();
                checkHover(restored,"Show");
                restored.nameButton.setText("Example");
                restored.codeField.setText("123 456");
                restored.progressLabel.setText("-".repeat(9));
                for (int percent : new int[]{75,90,100,109,125,150,156,175,200}) {
                    restored.setZoom(percent,false);
                    Dimension compact=host.getSize();
                    if (Math.abs(compact.width-compact.height*35.0/12)>0.5)
                        throw new AssertionError("Aspect ratio at "+percent+"%: "+compact);
                    if (percent<=100 && !compact.equals(new Dimension(233,80))) throw new AssertionError(compact);
                    if (percent==150 && !compact.equals(new Dimension(350,120))) throw new AssertionError(compact);
                    if (percent==156 && !compact.equals(new Dimension(365,125))) throw new AssertionError(compact);
                    if (percent==150) {
                        BufferedImage actual=new BufferedImage(compact.width,compact.height,BufferedImage.TYPE_INT_RGB);
                        Graphics2D ctx=actual.createGraphics();
                        restored.printAll(ctx); ctx.dispose();
                        try { javax.imageio.ImageIO.write(actual,"PNG",home.resolve("zoom150.png").toFile()); }
                        catch (java.io.IOException e) { throw new AssertionError(e); }
                    }
                    Dimension expanded=null;
                    for (int i=0;i<12;i++) {
                        restored.vault.toggle();
                        JButton copy=(JButton)((JPanel)rows.getComponent(1)).getComponent(0);
                        JLabel account=(JLabel)copy.getComponent(0), digits=(JLabel)copy.getComponent(1);
                        int rowHeight=Math.round(restored.px(20)*1.2f);
                        if (copy.getParent().getPreferredSize().height!=rowHeight || copy.getHeight()<rowHeight
                                || Math.abs(account.getFont().getSize2D()-restored.px(9)*1.2f)>0.01f
                                || !digits.getFont().equals(account.getFont())
                                || digits.getPreferredSize().height>digits.getHeight())
                            throw new AssertionError("List size at "+percent+": "+copy.getSize()+" "+digits.getSize());
                        if (account.getWidth()<=0 || account.getWidth()!=digits.getWidth()
                                || account.getHorizontalAlignment()!=SwingConstants.LEFT
                                || digits.getHorizontalAlignment()!=SwingConstants.RIGHT
                                || digits.getPreferredSize().width>digits.getWidth())
                            throw new AssertionError("Account/code layout at "+percent);
                        if (expanded==null) expanded=host.getSize();
                        if (!expanded.equals(host.getSize()) || host.getHeight()<=compact.height ||
                            !restored.getSize().equals(compact)) throw new AssertionError("Expand "+host.getSize());
                        restored.vault.toggle();
                        if (!compact.equals(host.getSize())) throw new AssertionError("Collapse "+host.getSize());
                    }
                    int edge=(int)Math.floor(compact.height*0.14);
                    for (JLabel part : new JLabel[]{restored.codeField,restored.copyLabel,
                            restored.nextLabel,restored.progressLabel}) {
                        if (!part.getFont().getFontName().equals(restored.font.getFontName())
                                || part.getY()<edge || part.getY()+part.getHeight()>compact.height-edge
                                || part.getWidth()<=0)
                            throw new AssertionError("LCD bounds or font at "+percent);
                    }
                    if (restored.progressLabel.getY()<restored.codeField.getY()+restored.codeField.getHeight())
                        throw new AssertionError("Timer overlaps digits");
                    Rectangle title=ink(restored.nameButton,"Example");
                    Rectangle numbers=ink(restored.codeField,"888 888");
                    if (title.y<=0 || title.y+title.height>restored.nameButton.getHeight()
                            || numbers.width<compact.width*0.55 || numbers.height<compact.height*0.33)
                        throw new AssertionError("Clipping at "+percent+" "+title+" "+numbers);
                }
                restored.setZoom(150,false);
                if (!restored.getSize().equals(new Dimension(350,120))) throw new AssertionError(restored.getSize());
                Rectangle full=ink(restored.progressLabel,"-".repeat(15));
                Rectangle last=ink(restored.progressLabel,"-");
                Rectangle digitsBounds=ink(restored.codeField,"888 888");
                if (full.x!=37 || last.width!=12 || full.x!=last.x || last.height!=3 || full.width!=264 || full.y!=91
                        || !digitsBounds.equals(new Rectangle(36,38,199,42))
                        || !restored.nameButton.getForeground().equals(new Color(150,150,150)))
                    throw new AssertionError("LCD reference: "+full+" "+last+" "+digitsBounds);
                BufferedImage preview=null, plain=null;
                String prefix=restored.providerPins.get("Example"), suffix=restored.suffixes.get("Example");
                for (int mask=0;mask<4;mask++) {
                    restored.providerPins.put("Example",(mask&1)!=0 ? prefix : "");
                    restored.suffixes.put("Example",(mask&2)!=0 ? suffix : "");
                    preview=new BufferedImage(350,120,BufferedImage.TYPE_INT_RGB);
                    Graphics2D graphics=preview.createGraphics();
                    restored.printAll(graphics); graphics.dispose();
                    if (mask==0) plain=preview;
                    int found=0;
                    for (int y=0;y<120;y++) for (int x=0;x<350;x++) {
                        if (preview.getRGB(x,y)==plain.getRGB(x,y)) continue;
                        if (y>=69 && y<=81 && Math.abs(x-26)<=6) found|=1;
                        else if (y>=69 && y<=81 && Math.abs(x-245)<=6) found|=2;
                        else throw new AssertionError("Unexpected pixel change outside markers");
                    }
                    if (found!=mask) throw new AssertionError("Incorrect markers");
                    if (mask==3) for(int y=69;y<=81;y++) {
                        boolean left=false,right=false;
                        for(int dx=-6;dx<=6;dx++) {
                            left |= preview.getRGB(26+dx,y)!=plain.getRGB(26+dx,y);
                            right |= preview.getRGB(245+dx,y)!=plain.getRGB(245+dx,y);
                        }
                        if (left!=right) throw new AssertionError("LCD marker alignment");
                    }
                }
                try { javax.imageio.ImageIO.write(preview,"PNG",home.resolve("preview.png").toFile()); }
                catch (java.io.IOException e) { throw new AssertionError(e); }
                restored.vault.toggle();
                VaultUI.CodeLabel testLabel=new VaultUI.CodeLabel();
                testLabel.setCodeFont(AuthenticatorGUI.codeFont(14));
                testLabel.setSize(132,28);
                int slot=testLabel.getFontMetrics(testLabel.getFont()).charWidth('*');
                if (testLabel.getInsets().right!=slot) throw new AssertionError("Suffix slot");
                Rectangle[] marks=new Rectangle[4];
                for (int mask=0;mask<4;mask++) {
                    testLabel.showCode("888 888",(mask&1)!=0,(mask&2)!=0);
                    marks[mask]=ink(testLabel,"888 888");
                }
                if (marks[1].x>=marks[0].x || marks[2].x!=marks[0].x ||
                        marks[1].getMaxX()!=marks[0].getMaxX() || marks[2].getMaxX()<=marks[0].getMaxX())
                    throw new AssertionError("List marker alignment");
                BufferedImage expandedPreview=new BufferedImage(host.getWidth(),host.getHeight(),BufferedImage.TYPE_INT_RGB);
                Graphics2D canvas=expandedPreview.createGraphics();
                host.getContentPane().printAll(canvas);
                canvas.dispose();
                try { javax.imageio.ImageIO.write(expandedPreview,"PNG",home.resolve("expanded.png").toFile()); }
                catch (java.io.IOException e) { throw new AssertionError(e); }
                restored.vault.toggle();
                restored.setZoom(125,true);
                host.dispose();
                restored.showEditWindow();
                restored.setZoom(100,false);
                restored.setSize(350,120);
                restored.doLayout();
                for (int scale : new int[]{1,2}) {
                    BufferedImage panel = new BufferedImage(350*scale,120*scale,2);
                    Graphics2D g = panel.createGraphics();
                    g.scale(scale,scale);
                    restored.printAll(g);
                    g.dispose();
                    if (panel.getRGB(1,1)==panel.getRGB(70*scale,40*scale)) throw new AssertionError();
                }
                try { QrTest.run(restored,home); }
                catch (Exception e) { throw new AssertionError(e); }
                restored.editWindow.dispose();
            });
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.out.println("PASS");
        System.exit(0);
    }
}
