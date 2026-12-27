package JAuth;

import java.awt.*;
import java.awt.event.KeyEvent;
import java.security.GeneralSecurityException;
import java.util.Arrays;
import javax.swing.*;

final class ChangePinDialog extends JDialog {
    final JPasswordField first = new JPasswordField(16);
    final JPasswordField repeat = new JPasswordField(16);
    final JButton cancel = new JButton("Cancel");
    private final JLabel message = new JLabel("Click Save in Edit to apply the new PIN.");
    private String verifier;

    static String prompt(JFrame owner) {
        ChangePinDialog dialog = new ChangePinDialog(owner);
        try {
            dialog.setVisible(true);
            return dialog.verifier;
        } finally {
            dialog.first.setText("");
            dialog.repeat.setText("");
            dialog.dispose();
        }
    }

    private ChangePinDialog(JFrame owner) {
        super(owner,"Change PIN",true);
        setDefaultCloseOperation(DISPOSE_ON_CLOSE);
        setResizable(false);
        JPanel form = new JPanel(new BorderLayout(10,10));
        form.setBorder(BorderFactory.createEmptyBorder(14,16,12,16));
        JPanel labels = new JPanel(new GridLayout(2,1,0,6));
        JPanel fields = new JPanel(new GridLayout(2,1,0,6));
        for (JPasswordField field : new JPasswordField[]{first,repeat}) {
            JLabel label = new JLabel(field==first ? "New PIN" : "Repeat PIN");
            label.setLabelFor(field);
            labels.add(label);
            fields.add(field);
        }
        form.add(labels,BorderLayout.WEST);
        form.add(fields,BorderLayout.CENTER);
        form.add(message,BorderLayout.NORTH);
        JPanel buttons = new JPanel(new FlowLayout(FlowLayout.CENTER,6,0));
        JButton ok = new JButton("OK");
        buttons.add(ok);
        buttons.add(cancel);
        form.add(buttons,BorderLayout.SOUTH);
        setContentPane(form);
        ok.addActionListener(e -> confirm());
        cancel.addActionListener(e -> dispose());
        first.addActionListener(e -> repeat.requestFocusInWindow());
        repeat.addActionListener(e -> confirm());
        getRootPane().setDefaultButton(ok);
        getRootPane().registerKeyboardAction(e -> dispose(),KeyStroke.getKeyStroke(KeyEvent.VK_ESCAPE,0),
                JComponent.WHEN_IN_FOCUSED_WINDOW);
        pack();
        setLocationRelativeTo(owner);
    }

    private void confirm() {
        char[] a=first.getPassword(), b=repeat.getPassword();
        try {
            if (EditorPin.blank(a)) {
                message.setText("Enter a new PIN.");
                first.requestFocusInWindow();
            } else if (!Arrays.equals(a,b)) {
                message.setText("PINs do not match.");
                repeat.selectAll();
                repeat.requestFocusInWindow();
            } else {
                verifier=EditorPin.create(a);
                dispose();
            }
        } catch (GeneralSecurityException error) {
            message.setText("Could not change the PIN.");
        } finally {
            Arrays.fill(a,'\0');
            Arrays.fill(b,'\0');
        }
    }
}
