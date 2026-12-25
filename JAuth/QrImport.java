package JAuth;

import java.awt.*;
import java.awt.datatransfer.*;
import java.awt.event.*;
import java.io.File;
import java.util.List;
import java.util.concurrent.ExecutionException;
import javax.swing.*;
import javax.swing.filechooser.FileNameExtensionFilter;

final class QrImport {
    private final AuthenticatorGUI ui;
    private final KeyStroke paste = KeyStroke.getKeyStroke(KeyEvent.VK_V,
            Toolkit.getDefaultToolkit().getMenuShortcutKeyMaskEx());

    QrImport(AuthenticatorGUI ui) { this.ui=ui; }

    void controls(JPanel panel) {
        JButton open=new JButton("QR file…"), clipboard=new JButton("Paste QR");
        open.addActionListener(e -> {
            JFileChooser picker=new JFileChooser();
            picker.setFileFilter(new FileNameExtensionFilter("Screenshots","png","jpg","jpeg","bmp","gif","tif","tiff"));
            if (picker.showOpenDialog(ui.editWindow)==JFileChooser.APPROVE_OPTION)
                read(picker.getSelectedFile(),null);
        });
        clipboard.addActionListener(e -> paste(null,e));
        clipboard.setToolTipText("Paste screenshot (Ctrl+V or ⌘V)");
        panel.add(open);
        panel.add(clipboard);
        for (Component button : panel.getComponents()) {
            if (button instanceof JButton) ((JButton)button).setMargin(new Insets(3,8,3,8));
        }
        JRootPane root=ui.editWindow.getRootPane();
        root.getInputMap(JComponent.WHEN_IN_FOCUSED_WINDOW).put(paste,"pasteQR");
        root.getActionMap().put("pasteQR",new AbstractAction() {
            public void actionPerformed(ActionEvent e) { paste(null,e); }
        });
    }

    void bind(JTextField field) {
        Action original=field.getActionMap().get(field.getInputMap().get(paste));
        field.getInputMap().put(paste,"pasteQR");
        field.getActionMap().put("pasteQR",new AbstractAction() {
            public void actionPerformed(ActionEvent e) { paste(original,e); }
        });
    }

    private void paste(Action fallback, ActionEvent event) {
        try {
            Transferable input=Toolkit.getDefaultToolkit().getSystemClipboard().getContents(null);
            if (fallback!=null && (input==null || (!input.isDataFlavorSupported(DataFlavor.imageFlavor)
                    && !input.isDataFlavorSupported(DataFlavor.javaFileListFlavor)))) {
                fallback.actionPerformed(event);
                return;
            }
            read(null,input);
        } catch (IllegalStateException e) { message("Clipboard busy. Please try again."); }
    }

    private void message(String text) {
        JOptionPane.showMessageDialog(ui.editWindow,text,"Import QR",JOptionPane.INFORMATION_MESSAGE);
    }

    private void read(File file,Transferable input) {
        JDialog busy=new JDialog(ui.editWindow,"Import QR",true);
        busy.setDefaultCloseOperation(WindowConstants.DO_NOTHING_ON_CLOSE);
        busy.add(new JLabel("Scanning screenshot locally…",SwingConstants.CENTER));
        busy.setSize(300,100);
        busy.setLocationRelativeTo(ui.editWindow);
        SwingWorker<List<QrAccount>,Void> worker=new SwingWorker<>() {
            protected List<QrAccount> doInBackground() throws Exception {
                return QrAccount.scan(file==null ? QrAccount.clipboard(input) : QrAccount.file(file));
            }
            protected void done() { busy.dispose(); }
        };
        worker.execute();
        busy.setVisible(true);
        try {
            List<QrAccount> accounts=worker.get();
            for (int i=0;i<accounts.size();i++) {
                QrAccount account=accounts.get(i);
                JTextField name=new JTextField(account.name,28);
                while (true) {
                    int answer=JOptionPane.showConfirmDialog(ui.editWindow,
                            new Object[]{"Name",name,"TOTP  ·  SHA1  ·  6 digits  ·  30 s","Review the row before saving."},
                            "Import QR ("+(i+1)+"/"+accounts.size()+")",JOptionPane.OK_CANCEL_OPTION);
                    if (answer!=JOptionPane.OK_OPTION) break;
                    try { stage(account,name.getText().strip()); break; }
                    catch (QrAccount.Problem e) { message(e.getMessage()); }
                }
            }
        } catch (ExecutionException e) {
            message(e.getCause() instanceof QrAccount.Problem ? e.getCause().getMessage() : "Cannot read screenshot.");
        } catch (InterruptedException e) { Thread.currentThread().interrupt(); }
    }

    void stage(QrAccount account,String name) throws QrAccount.Problem {
        if (name.isBlank() || name.length()>256) throw new QrAccount.Problem("Choose a name of 1–256 characters.");
        JPanel empty=null;
        for (JPanel row : ui.providerSecretPanels) {
            String existing=((JTextField)row.getComponent(0)).getText().strip();
            if (existing.equalsIgnoreCase(name)) throw new QrAccount.Problem("Name already in use. Choose a different name.");
            if (existing.isEmpty() && ((JTextField)row.getComponent(1)).getText().isEmpty()
                    && ((JTextField)row.getComponent(2)).getText().isEmpty()
                    && ((JTextField)row.getComponent(3)).getText().isEmpty()) empty=row;
        }
        if (empty==null) {
            if (ui.providerSecretPanels.size()>=500) throw new QrAccount.Problem("Account limit reached.");
            ui.addRow();
            empty=ui.providerSecretPanels.get(ui.providerSecretPanels.size()-1);
        }
        ((JTextField)empty.getComponent(0)).setText(name);
        ((JTextField)empty.getComponent(1)).setText(account.secret);
        ui.editWindow.validate();
        empty.scrollRectToVisible(new Rectangle(empty.getSize()));
        empty.getComponent(2).requestFocusInWindow();
    }
}
