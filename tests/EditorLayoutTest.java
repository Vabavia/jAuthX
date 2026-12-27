package JAuth;

import java.awt.*;
import java.nio.file.*;
import javax.swing.*;

/** Exercise the native window manager between resize events, including on Retina. */
public final class EditorLayoutTest {
    private static AuthenticatorGUI ui;

    private static void check() {
        JFrame frame = ui.editWindow;
        JScrollPane scroll = (JScrollPane)SwingUtilities.getAncestorOfClass(JScrollPane.class,ui.table);
        JViewport viewport = scroll.getViewport();
        if (!frame.isResizable() || scroll.getHorizontalScrollBar().isVisible()
                || viewport.getViewSize().width != viewport.getExtentSize().width)
            throw new AssertionError("Editor width: "+frame.getSize()+" "+viewport.getViewSize());
        JPanel header = (JPanel)ui.table.getComponent(0);
        if (!ui.replacementPin.isShowing() || !ui.repeatPin.isShowing()
                || ui.repeatPin.getVisibleRect().width!=ui.repeatPin.getWidth()
                || ui.repeatPin.getVisibleRect().height!=ui.repeatPin.getHeight())
            throw new AssertionError("Clipped PIN fields");
        JPanel confirm = (JPanel)ui.saveButton.getParent();
        JButton cancel = (JButton)confirm.getComponent(1);
        int right = confirm.getWidth()-cancel.getX()-cancel.getWidth();
        if (confirm.getComponentCount()!=2 || !cancel.getText().equals("Cancel")
                || Math.abs(ui.saveButton.getX()-right)>1 || !confirm.isShowing()
                || confirm.getY()<ui.buttonPanel.getY()+ui.buttonPanel.getHeight())
            throw new AssertionError("Save and Cancel placement");
        for (JPanel row : ui.providerSecretPanels) {
            for (int i=0;i<4;i++) {
                Rectangle field = row.getComponent(i).getBounds();
                if (field.x<0 || field.width<=0 || field.x+field.width>viewport.getExtentSize().width
                        || !field.equals(header.getComponent(i).getBounds()))
                    throw new AssertionError("Column "+i+" "+field+" at "+frame.getSize());
            }
        }
        for (Component group : ui.buttonPanel.getComponents()) {
            for (Component button : ((JPanel)group).getComponents()) {
                if (!button.isShowing()) throw new AssertionError("Missing control");
                Rectangle bounds = SwingUtilities.convertRectangle(group,button.getBounds(),ui.buttonPanel);
                if (!ui.buttonPanel.getVisibleRect().contains(bounds))
                    throw new AssertionError("Clipped button "+bounds+" at "+frame.getSize());
            }
        }
        System.out.println("Editor "+frame.getSize()+" table "+ui.table.getWidth()+" footer "+ui.buttonPanel.getHeight());
    }

    public static void main(String[] args) {
        try {
            Path home = Paths.get(System.getenv("JAUTH_HOME")).toRealPath();
            if (!home.equals(Paths.get(System.getProperty("user.home")).toRealPath())
                    || !home.getFileName().toString().startsWith("prefix-test-"))
                throw new IllegalArgumentException("Use a temporary test profile");
            UIManager.setLookAndFeel(UIManager.getSystemLookAndFeelClassName());
            SwingUtilities.invokeAndWait(() -> {
                ui = PrefixTest.open();
                ui.vault.keychain.setVisible(true);
                ui.changePin.doClick(0);
                for (int i=1;i<7;i++) ui.addRow();
                for (Component field : ui.providerSecretPanels.get(1).getComponents())
                    ((JTextField)field).setText("W".repeat(200));
            });
            for (int width : new int[]{0,820,1,1100}) {
                SwingUtilities.invokeAndWait(() -> {
                    if (width==1) ui.editWindow.setSize(ui.editWindow.getMinimumSize());
                    else if (width>0) ui.editWindow.setSize(width,460);
                });
                Thread.sleep(250);
                SwingUtilities.invokeAndWait(() -> {
                    check();
                    if (width>1 && ui.editWindow.getWidth()!=width) throw new AssertionError("Resize refused");
                    if (width==1) {
                        Dimension size = ui.editWindow.getSize();
                        ui.addRow();
                        if (!size.equals(ui.editWindow.getSize())) throw new AssertionError("Resize on add");
                        check();
                    }
                });
            }
            SwingUtilities.invokeAndWait(() -> {
                ui.selectedPanel=ui.providerSecretPanels.get(0);
                ui.deleteRow();
                if (ui.providerSecrets.isEmpty()) throw new AssertionError("Deleted before saving");
                ((JButton)ui.saveButton.getParent().getComponent(1)).doClick(0);
                if (ui.editWindow.isVisible() || Files.exists(home.resolve("JAuthX_Save")))
                    throw new AssertionError("Cancel must close without saving");
                ui.showEditWindow();
                if (ui.providerSecretPanels.size()!=1) throw new AssertionError("Cancelled rows retained");
                ui.editWindow.dispose();
            });
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
        System.out.println("PASS");
        System.exit(0);
    }
}
