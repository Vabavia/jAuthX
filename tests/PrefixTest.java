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

    static AuthenticatorGUI open() {
        AuthenticatorGUI ui = new AuthenticatorGUI(new BufferedImage(1,1,2), new Font("Dialog",0,12));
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
                JFrame host = new JFrame();
                host.add(restored);
                host.setSize(350,120);
                host.validate();
                restored.vault.toggle();
                if (host.getContentPane().getComponentCount()!=2) throw new AssertionError("Expand");
                restored.vault.toggle();
                if (host.getContentPane().getComponentCount()!=1) throw new AssertionError("Collapse");
                host.dispose();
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
