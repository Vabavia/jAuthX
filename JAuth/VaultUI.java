package JAuth;

import java.awt.*;
import java.awt.datatransfer.StringSelection;
import java.nio.file.*;
import java.util.*;
import javax.crypto.Mac;
import javax.crypto.spec.SecretKeySpec;
import javax.swing.*;

final class VaultUI {
    private static final float LIST_SCALE = 1.2f;
    private final AuthenticatorGUI ui;
    private final JPanel list = new JPanel(new GridLayout(0,1,0,3));
    private final JScrollPane scroll = new JScrollPane(list);
    static final class CodeLabel extends JLabel {
        private boolean prefix, suffix;

        CodeLabel() { super("", SwingConstants.RIGHT); }

        void setCodeFont(Font font) {
            setFont(font);
            int slot=getFontMetrics(font).charWidth('*');
            setBorder(BorderFactory.createEmptyBorder(0,slot,0,slot));
        }

        void showCode(String text,boolean before,boolean after) {
            if (prefix!=before || suffix!=after) repaint();
            prefix=before;
            suffix=after;
            setText(text);
        }

        @Override protected void paintComponent(Graphics graphics) {
            super.paintComponent(graphics);
            if (!prefix && !suffix) return;
            Graphics2D g=(Graphics2D)graphics.create();
            try {
                FontMetrics metrics=getFontMetrics(getFont());
                int slot=getInsets().right;
                double right=getWidth()-slot;
                double center=getBaseline(getWidth(),getHeight())+
                        getFont().createGlyphVector(metrics.getFontRenderContext(),"0").getVisualBounds().getMaxY()-slot*0.82/2;
                g.setColor(getForeground());
                if (prefix) AuthenticatorGUI.drawAsterisk(g,right-metrics.stringWidth(getText())-slot/2.0,center,slot*0.82);
                if (suffix) AuthenticatorGUI.drawAsterisk(g,right+slot/2.0,center,slot*0.82);
            } finally { g.dispose(); }
        }
    }

    private static final class AccountButton extends JButton {
        final JLabel account = new JLabel("",SwingConstants.LEFT);
        final CodeLabel digits = new CodeLabel();

        AccountButton(String name) {
            setLayout(new GridLayout(1,2));
            account.putClientProperty("html.disable",Boolean.TRUE);
            account.setText(name);
            add(account);
            add(digits);
            getAccessibleContext().setAccessibleName("Copy code for "+name);
            setToolTipText("Copy with prefix and suffix — "+name);
        }
    }

    private final Map<String,AccountButton> buttons = new LinkedHashMap<>();
    private final Map<String,JButton> selectors = new LinkedHashMap<>();
    private final javax.swing.Timer timer = new javax.swing.Timer(1000,e -> refresh());
    final JCheckBox keychain = new JCheckBox("macOS Keychain");

    VaultUI(AuthenticatorGUI ui) {
        this.ui = ui;
        keychain.setVisible(Keychain.available);
    }

    boolean toggle() {
        JFrame frame = (JFrame) SwingUtilities.getWindowAncestor(ui);
        boolean expand = scroll.getParent() == null;
        if (expand) {
            rebuild();
            frame.add(scroll,BorderLayout.SOUTH);
            timer.start();
        } else {
            timer.stop();
            frame.remove(scroll);
        }
        ui.setExpanded(expand);
        frame.pack();
        frame.repaint();
        return expand;
    }
    void rebuild() {
        buttons.clear();
        selectors.clear();
        list.removeAll();
        for (String name : ui.providerSecrets.keySet()) {
            AccountButton button = new AccountButton(name);
            button.addActionListener(e -> copy(name,code(name)));
            buttons.put(name,button);
            JButton select = new JButton("↑");
            select.setToolTipText("Show in main window");
            select.getAccessibleContext().setAccessibleName("Show in main window");
            select.setMargin(new Insets(1,1,1,1));
            select.addActionListener(e -> {
                ui.currentProvider = name;
                ui.updateName(0);
            });
            selectors.put(name,select);
            JPanel row = new JPanel(new BorderLayout(3,0));
            button.setMargin(new Insets(1,2,1,2));
            row.add(button,BorderLayout.CENTER);
            row.add(select,BorderLayout.EAST);
            list.add(row);
        }
        updateSelection();
        resizeList();
        if (scroll.getParent()!=null) SwingUtilities.getWindowAncestor(ui).pack();
    }

    void updateSelection() {
        selectors.forEach((name,button) -> {
            boolean active=name.equals(ui.currentProvider);
            button.setText(active ? "✓" : "↑");
            button.setEnabled(!active);
        });
    }

    void resizeList() {
        Font selectorFont = new Font(Font.DIALOG,Font.BOLD,10).deriveFont(ui.px(10)*LIST_SCALE);
        Font rowFont = AuthenticatorGUI.codeFont(9).deriveFont(ui.px(9)*LIST_SCALE);
        int rowHeight = Math.round(ui.px(20)*LIST_SCALE);
        for (JButton button : selectors.values()) {
            button.setFont(selectorFont);
            button.setPreferredSize(new Dimension(ui.px(22),rowHeight));
        }
        for (AccountButton button : buttons.values()) {
            button.account.setFont(rowFont);
            button.digits.setCodeFont(rowFont);
        }
        refresh();
        list.setPreferredSize(null);
        list.setPreferredSize(new Dimension(1,list.getPreferredSize().height));
        scroll.setPreferredSize(new Dimension(ui.getPreferredSize().width,
                Math.min(ui.px(220),list.getPreferredSize().height+6)));
        list.revalidate();
        list.repaint();
    }

    String code(String name) {
        String secret = ui.providerSecrets.get(name);
        if (secret == null || secret.isBlank() || secret.equals(ui.defaultSecret)) return "";
        try {
            Mac mac = Mac.getInstance("HmacSHA1");
            mac.init(new SecretKeySpec(Base32String.decode(secret),"HmacSHA1"));
            return new PasscodeGenerator(mac).generateTimeoutCode();
        } catch (Exception e) { return ""; }
    }

    private void refresh() {
        buttons.forEach((name,button) -> {
            String value = code(name);
            button.setEnabled(!value.isEmpty());
            String digits=value.isEmpty() ? "—" : value.substring(0,3)+" "+value.substring(3);
            button.account.setEnabled(button.isEnabled());
            button.digits.setEnabled(button.isEnabled());
            button.digits.showCode(digits,
                    !value.isEmpty() && !ui.providerPins.getOrDefault(name,"").isEmpty(),
                    !value.isEmpty() && !ui.suffixes.getOrDefault(name,"").isEmpty());
        });
    }

    String formatted(String name, String value) {
        return ui.providerPins.getOrDefault(name,"")+value+ui.suffixes.getOrDefault(name,"");
    }

    void copy(String name, String value) {
        if (value.matches("[0-9]{6}"))
            Toolkit.getDefaultToolkit().getSystemClipboard().setContents(new StringSelection(formatted(name,value)),null);
    }

    void controls(JPanel panel) {
        JButton export = new JButton("Export…"), restore = new JButton("Import…");
        export.addActionListener(e -> transfer(true));
        restore.addActionListener(e -> transfer(false));
        panel.add(export);
        panel.add(restore);
        keychain.setSelected(ui.useKeychain);
        panel.add(keychain);
    }

    private void transfer(boolean export) {
        JFileChooser chooser = new JFileChooser();
        if (export) chooser.setSelectedFile(new java.io.File("accounts.jauthx"));
        if ((export ? chooser.showSaveDialog(ui.editWindow) : chooser.showOpenDialog(ui.editWindow))
                != JFileChooser.APPROVE_OPTION) return;
        Path path = chooser.getSelectedFile().toPath();
        JPasswordField first = new JPasswordField(), second = new JPasswordField();
        Object[] fields = export ? new Object[]{"New transfer password (12+ characters)",first,"Repeat password",second}
                : new Object[]{"Transfer password",first};
        if (JOptionPane.showConfirmDialog(ui.editWindow,fields,"Encrypted transfer",JOptionPane.OK_CANCEL_OPTION)
                != JOptionPane.OK_OPTION) return;
        char[] pw = first.getPassword(), again = second.getPassword();
        try {
            if (export) {
                if (!Arrays.equals(pw,again)) throw new IllegalArgumentException("Passwords differ");
                ui.fromEditor().exportTo(path,pw);
                JOptionPane.showMessageDialog(ui.editWindow,"Encrypted export saved.");
            } else {
                Accounts incoming = Accounts.importFrom(path,pw);
                Accounts current = ui.fromEditor();
                if (incoming.entries.size()+current.entries.size()>500) throw new java.io.IOException();
                int added = 0;
                for (String name : incoming.entries.keySet()) {
                    if (current.entries.containsKey(name)) continue;
                    String[] a = incoming.entries.get(name);
                    ui.addProviderRow(name,a[0],a[1],a[2]);
                    added++;
                }
                ui.table.remove(ui.buttonPanel);
                ui.table.add(ui.buttonPanel);
                ui.extraTableRows += added;
                ui.resizeEditWindow(ui.providerSecretPanels.size());
                ui.editWindow.validate();
                JOptionPane.showMessageDialog(ui.editWindow,added+" added for review, "+
                    (incoming.entries.size()-added)+" duplicate names skipped. Click Save to keep changes.");
            }
        } catch (FileAlreadyExistsException e) {
            JOptionPane.showMessageDialog(ui.editWindow,"Choose a new file name. Existing files are never replaced.");
        } catch (Exception e) {
            JOptionPane.showMessageDialog(ui.editWindow,export ? "Check names, destination and password (12+ characters)."
                    : "Cannot import. Check the file and password.");
        } finally {
            Arrays.fill(pw,(char)0);
            Arrays.fill(again,(char)0);
            first.setText(""); second.setText("");
        }
    }
}
