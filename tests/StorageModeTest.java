package JAuth;

import java.nio.file.*;
import java.util.Arrays;
import javax.swing.*;

/** Use synthetic records and an isolated directory. Never access a real Keychain. */
public final class StorageModeTest {
    private static void change(AuthenticatorGUI ui,boolean cancel) {
        java.awt.Dimension size=ui.editWindow.getSize();
        Throwable[] error={null};
        boolean[] shown={false};
        SwingUtilities.invokeLater(() -> {
            for (java.awt.Window window : ui.editWindow.getOwnedWindows()) {
                if (!(window instanceof ChangePinDialog) || !window.isShowing()) continue;
                ChangePinDialog dialog=(ChangePinDialog)window;
                shown[0]=true;
                try {
                    if (!dialog.isModal() || dialog.first.getWidth()<=0 || dialog.repeat.getWidth()!=dialog.first.getWidth())
                        throw new AssertionError("PIN dialog layout");
                    JButton ok=dialog.getRootPane().getDefaultButton();
                    ok.doClick(0);
                    if (!dialog.isShowing()) throw new AssertionError("Blank PIN accepted");
                    dialog.first.setText("0017");
                    dialog.repeat.setText("0018");
                    ok.doClick(0);
                    if (!dialog.isShowing()) throw new AssertionError("Mismatched PIN accepted");
                    dialog.repeat.setText("0017");
                    (cancel ? dialog.cancel : ok).doClick(0);
                    if (dialog.isShowing()) throw new AssertionError("Dialog still open");
                } catch (Throwable e) { error[0]=e; }
                finally { dialog.dispose(); }
                return;
            }
        });
        ui.changePin.doClick(0);
        if (error[0]!=null) throw new AssertionError(error[0]);
        if (!shown[0] || !size.equals(ui.editWindow.getSize())) throw new AssertionError("PIN editor resize");
    }

    static void run(Path home) throws Exception {
        Path key = home.resolve("JAuthX_KS"), save = home.resolve("JAuthX_Save");
        Path marker = home.resolve(".jauthx-keychain");
        AuthenticatorGUI ui = PrefixTest.open();
        ui.editWindow.dispose();
        ui.password = "test-pin";
        Accounts data = new Accounts();
        data.add("Example","AAAAAAAAAAAAAAAA","before","after");
        ui.useKeychain = true;
        Files.createFile(marker);
        ui.switchToFiles(data.encode(ui.password));
        if (Files.exists(marker)) throw new AssertionError("Storage marker");
        byte[] oldKey=Files.readAllBytes(key), oldSave=Files.readAllBytes(save);
        data.add("Second","BBBBBBBBBBBBBBBB","","");
        Files.createFile(marker);
        ui.switchToFiles(data.encode(ui.password));
        try (DirectoryStream<Path> backups=Files.newDirectoryStream(home,".jauthx-backup-*")) {
            Path backup=backups.iterator().next();
            if (!Arrays.equals(oldKey,Files.readAllBytes(backup.resolve("JAuthX_KS")))
                    || !Arrays.equals(oldSave,Files.readAllBytes(backup.resolve("JAuthX_Save"))))
                throw new AssertionError("Previous files not preserved");
        }
        AuthenticatorGUI restored=PrefixTest.open();
        if (restored.useKeychain || !restored.password.equals(ui.password)
                || restored.providerSecrets.size()!=2 || !"after".equals(restored.suffixes.get("Example")))
            throw new AssertionError("File reload failed");
        restored.editWindow.dispose();
        restored.vault.keychain.setSelected(true); // unsaved checkbox must not change the gate
        restored.editPasswordCheck();
        if (!restored.frame.isShowing()) throw new AssertionError("PIN prompt missing");
        restored.pass.setText("incorrect");
        restored.frame.getRootPane().getDefaultButton().doClick(0);
        if (restored.editWindow.isShowing()) throw new AssertionError("Accepted wrong PIN");
        restored.pass.setText(ui.password);
        restored.frame.getRootPane().getDefaultButton().doClick(0);
        if (!restored.editWindow.isShowing()) throw new AssertionError("Correct PIN rejected");
        change(restored,true);
        if (restored.changePin.getText().contains("*")) throw new AssertionError("Dialog Cancel");
        change(restored,false);
        byte[] before=Files.readAllBytes(save);
        ((JButton)restored.saveButton.getParent().getComponent(1)).doClick(0);
        restored.showEditWindow();
        if (!Arrays.equals(before,Files.readAllBytes(save)) || !restored.password.equals(ui.password)
                || restored.changePin.getText().contains("*"))
            throw new AssertionError("Cancelled PIN change");
        restored.vault.keychain.setSelected(true);
        if (restored.changePin.isEnabled()) throw new AssertionError("PIN enabled for Keychain");
        restored.vault.keychain.setSelected(false);
        change(restored,false);
        if (!restored.save() || restored.password.equals("0017") || restored.password.equals(ui.password))
            throw new AssertionError("PIN verifier not saved");
        restored.editWindow.dispose();
        AuthenticatorGUI reopened=PrefixTest.open();
        if (!reopened.password.equals(restored.password) || reopened.providerSecrets.size()!=2)
            throw new AssertionError("PIN change not persisted");
        reopened.editWindow.dispose();
        reopened.editPasswordCheck();
        for (String wrong : new String[]{ui.password, "17", reopened.password}) {
            reopened.pass.setText(wrong);
            reopened.frame.getRootPane().getDefaultButton().doClick(0);
            if (reopened.editWindow.isShowing()) throw new AssertionError("Incorrect PIN accepted after change");
        }
        reopened.pass.setText("0017");
        reopened.frame.getRootPane().getDefaultButton().doClick(0);
        if (!reopened.editWindow.isShowing()) throw new AssertionError("New PIN rejected");
        reopened.editWindow.dispose();
    }

    public static void main(String[] args) throws Exception {
        Path home=Paths.get(System.getenv("JAUTH_HOME")).toRealPath();
        if (!home.getFileName().toString().startsWith("prefix-test-")
                || !home.equals(Paths.get(System.getProperty("user.home")).toRealPath()))
            throw new IllegalArgumentException("Use a fresh test directory");
        try (DirectoryStream<Path> files=Files.newDirectoryStream(home)) {
            if (files.iterator().hasNext()) throw new IllegalArgumentException("Expected empty profile");
        }
        try {
            SwingUtilities.invokeAndWait(() -> {
                try { run(home); }
                catch (Exception e) { throw new AssertionError(e); }
            });
            System.out.println("PASS");
            System.exit(0);
        } catch (Throwable error) {
            error.printStackTrace();
            System.exit(1);
        }
    }
}
