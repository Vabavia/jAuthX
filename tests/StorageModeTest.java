package JAuth;

import java.nio.file.*;
import java.util.Arrays;
import javax.swing.*;

/** Use synthetic records and an isolated directory. Never access a real Keychain. */
public final class StorageModeTest {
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
        restored.changePin.doClick(0);
        try { restored.pinForSave(); throw new AssertionError("Blank PIN accepted"); }
        catch (IllegalArgumentException expected) {}
        restored.replacementPin.setText("0017");
        restored.repeatPin.setText("0018");
        try { restored.pinForSave(); throw new AssertionError("Mismatched PIN accepted"); }
        catch (IllegalArgumentException expected) {}
        restored.repeatPin.setText("0017");
        byte[] before=Files.readAllBytes(save);
        ((JButton)restored.saveButton.getParent().getComponent(1)).doClick(0);
        restored.showEditWindow();
        if (!Arrays.equals(before,Files.readAllBytes(save)) || !restored.password.equals(ui.password)
                || restored.changePin.isSelected() || restored.replacementPin.getPassword().length!=0)
            throw new AssertionError("Cancelled PIN change");
        restored.vault.keychain.setSelected(true);
        if (restored.changePin.isEnabled()) throw new AssertionError("PIN enabled for Keychain");
        restored.vault.keychain.setSelected(false);
        restored.changePin.doClick(0);
        restored.replacementPin.setText("0017");
        restored.repeatPin.setText("0017");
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
