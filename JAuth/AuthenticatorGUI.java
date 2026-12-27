package JAuth;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import javax.crypto.SecretKey;
import javax.crypto.spec.IvParameterSpec;
import javax.crypto.spec.SecretKeySpec;
import javax.imageio.ImageIO;
import javax.swing.*;
import javax.swing.text.DefaultStyledDocument;
import javax.swing.text.Document;
import java.awt.*;
import java.awt.datatransfer.StringSelection;
import java.awt.event.*;
import java.io.*;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.security.KeyStore;
import java.security.KeyStore.PasswordProtection;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.regex.Pattern;

public final class AuthenticatorGUI extends JPanel implements FocusListener, ActionListener, MouseListener, MouseMotionListener {
    // Swing applies the display scale separately on each monitor.
    private static final int ART_WIDTH = 350, ART_HEIGHT = 120;
    private static final int BASE_HEIGHT = 80;
    private static final double ASPECT = (double)ART_WIDTH / ART_HEIGHT;
    private static final Color BEZEL_TEXT = new Color(150,150,150);
    private static final Color BEZEL_HOVER = new Color(180,180,180);
    private int zoom = 100;
    int px(int units) { return (int)Math.round(units * (double)zoom / 100.0); }
    private final JLabel grip = new JLabel() {
        @Override protected void paintComponent(Graphics g) {
            g.setColor(BEZEL_TEXT);
            for (int i=4; i<=12; i+=4)
                g.drawLine(getWidth()-i-2,getHeight()-3,getWidth()-3,getHeight()-i-2);
        }
    };
    private final JLabel all = new JLabel("Show ▾");

    private static File getStorageDirectory() {
        String override = System.getenv("JAUTH_HOME");
        return new File(override == null || override.trim().isEmpty()
                ? System.getProperty("user.home")
                : override);
    }

    private static String getKeyStoreFileName() {
        return new File(getStorageDirectory(), "JAuthX_KS").getAbsolutePath();
    }

    final Map<String,String> suffixes = new LinkedHashMap<>();
    boolean useKeychain;
    final VaultUI vault = new VaultUI(this);
    final QrImport qr = new QrImport(this);
    private static File marker() { return new File(getStorageDirectory(), ".jauthx-keychain"); }

    // Measurements in the original 350 x 120 window, excluding the desktop.
    // Keep a fixed glyph template so a leading 1 or a shorter timer cannot shift the display.
    private final class LcdLabel extends JLabel {
        private final String sample;
        private final int left, top, width, height;
        LcdLabel(String text, String sample, int left, int top, int width, int height) {
            super(text);
            this.sample=sample;
            this.left=left;
            this.top=top;
            this.width=width;
            this.height=height;
        }
        @Override protected void paintComponent(Graphics graphics) {
            if (getText().isEmpty()) return;
            Graphics2D g=(Graphics2D)graphics.create();
            try {
                g.setRenderingHint(RenderingHints.KEY_ANTIALIASING,RenderingHints.VALUE_ANTIALIAS_ON);
                g.setRenderingHint(RenderingHints.KEY_FRACTIONALMETRICS,RenderingHints.VALUE_FRACTIONALMETRICS_ON);
                g.setColor(getForeground());
                java.awt.font.FontRenderContext context=g.getFontRenderContext();
                java.awt.geom.Rectangle2D bounds=getFont().createGlyphVector(context,sample).getVisualBounds();
                g.translate(refX(left)-getX(),refY(top)-getY());
                g.scale((refX(left+width)-refX(left))/bounds.getWidth(),
                        (refY(top+height)-refY(top))/bounds.getHeight());
                g.translate(-bounds.getX(),-bounds.getY());
                g.fill(getFont().createGlyphVector(context,getText()).getOutline());
            } finally { g.dispose(); }
        }
    }
    private double refX(int x) { return x * getWidth()/(double)ART_WIDTH; }
    private double refY(int y) { return y * getHeight()/(double)ART_HEIGHT; }

    public JLabel codeField = new LcdLabel("--- ---","888 888",36,38,199,42);
    public JLabel copyLabel = new LcdLabel("Copy","Copy",263,33,46,17);
    public JLabel nextLabel = new LcdLabel("Next","Next",263,61,46,17);
    public JLabel progressLabel = new LcdLabel("","-".repeat(15),37,91,264,3);
    public JLabel closeLabel = new JLabel("x");
    public JLabel nameButton = new JLabel("");
    public JLabel editButton = new JLabel("Edit");
    public JPasswordField pass = new JPasswordField(4);
    public JFrame frame = new JFrame();
    public JButton addButton = new JButton("+");
    public JButton minusButton = new JButton("-");
    public JButton saveButton = new JButton("Save");
    public JPanel table = new JPanel();
    public JPasswordField newPass = new JPasswordField(4);
    public JFrame firstFrame = new JFrame();
    public ArrayList<JTextField> boxes = new ArrayList<JTextField>(0);
    public ArrayList<JButton> buttons = new ArrayList<JButton>(0);

    //List of provider secret panels; used for removing and saving
    public ArrayList<JPanel> providerSecretPanels = new ArrayList<JPanel>(0);
    public JLabel nextButton = new JLabel(">>>");
    public JFrame editWindow = new JFrame();

    //Bottom panel of buttons in the edit window
    public JPanel buttonPanel;

    public Color noFocusBackgroundColor;
    public Color focusBackgroundColor;

    public Image image;
    public Image icon;

    public InputStream fontStream;

    public String secret;
    public String password = "";
    final JCheckBox changePin = new JCheckBox("Change PIN");
    final JPasswordField replacementPin = new JPasswordField(12);
    final JPasswordField repeatPin = new JPasswordField(12);
    private final JPanel pinFields = new JPanel(new FlowLayout(FlowLayout.CENTER,6,3));
    private boolean authorizingEditor;
    public int rows;

    public ArrayList<String> secrets = new ArrayList<String>(0);
    public ArrayList<String> providers = new ArrayList<String>(0);

    //Map of the providers and secrets
    public Map<String, String> providerSecrets = new LinkedHashMap<String, String>();
    public Map<String, String> providerPins = new LinkedHashMap<String, String>();

    //The number of empty rows to display in the edit table
    public int extraTableRows = 0;

    //The edit window panel that has the current focus
    public JPanel selectedPanel;

    public int placeInList = 0;
    public int placeInBoxes = -1;

    public Mac mac;
    public PasscodeGenerator pcg;
    public Font font;

    public boolean shownextcode = false;

    public String currcode;
    public String nextcode;

    public Color darkred = new Color(150, 0, 0);

    //Some defaults
    public String defaultProvider = new String("FASRC");
    public String defaultSecret = new String("DUMMY-SECRET");

    //Replaces placeInList
    public String currentProvider;

    private byte[] iv = {(byte) 1, (byte) 1, (byte) 1, (byte) 1, (byte) 1, (byte) 1, (byte) 1, (byte) 1,};
    private PasswordProtection keyPassword = new PasswordProtection("pw-secret".toCharArray());
    ;

    public AuthenticatorGUI(Image image, Font font) {
        pinFields.add(new JLabel("New PIN"));
        pinFields.add(replacementPin);
        pinFields.add(new JLabel("Repeat PIN"));
        pinFields.add(repeatPin);
        changePin.addItemListener(e -> {
            pinFields.setVisible(changePin.isSelected());
            if (changePin.isSelected()) replacementPin.requestFocusInWindow();
            else clearPinFields();
        });
        vault.keychain.addItemListener(e -> updatePinControls());
        editWindow.addComponentListener(new ComponentAdapter() {
            @Override public void componentHidden(ComponentEvent e) {
                if (!editWindow.isVisible()) clearPinFields();
            }
        });
        zoom = readZoom();
        this.saveDecrypt();
        try {
            if (this.providerSecrets.size() == 0) {
                this.providerSecrets.put(this.defaultProvider, this.defaultSecret);
            }

            this.currentProvider = this.providerSecrets.keySet().toArray(new String[this.providerSecrets.size()])[0];

            this.setSecret(this.providerSecrets.get(this.currentProvider));
            if (!useKeychain && this.password.isEmpty()) {
                this.setPassword();
            }
            this.font = font;
            this.image = image;

        } catch (Exception e) {
            e.printStackTrace();
        }

        if (!this.providerSecrets.get(this.currentProvider).equals("DUMMY-SECRET")) {
            this.setSecret(this.providerSecrets.get(this.currentProvider));
            if (this.providerSecrets.size() != 0 || !this.currentProvider.equals("")) {
                nameButton.setText(this.currentProvider); // update provider
            } else {
                nameButton.setText("Edit Secrets");
            } // displays current provider
            if (nameButton.getText().trim().equals("")) {
                nameButton.setText("Edit Secrets");
            }
        } else {
            nameButton.setText("Edit Secrets");
            codeField.setText("--- ---");
            this.setSecret("");
        }
        componentInit();
    }

    public void setSecret(String secret) {
        try {
            this.pcg = null;
            this.secret = secret;
            if (!secret.trim().equals("")) {
                // Do the magic with the secret key
                final byte[] keybytes = Base32String.decode(secret);

                this.mac = Mac.getInstance("HMACSHA1");
                this.mac.init(new SecretKeySpec(keybytes, ""));

                this.pcg = new PasscodeGenerator(mac);
            }
        } catch (Exception e) {
            e.printStackTrace();
        }

    }

    public void setPassword() {
        firstFrame.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
        showPin(firstFrame,newPass,true);
    }

    private void showPin(JFrame dialog, JPasswordField field, boolean create) {
        String title = create ? "Create PIN" : "Enter PIN";
        dialog.setTitle("jAuthX");
        dialog.setResizable(false);
        float scale = zoom/100f;
        Image logo = new ImageIcon(getClass().getResource("logo/logo128.png")).getImage();
        dialog.setIconImage(logo);
        JPanel content = new JPanel(new BorderLayout(px(6),0));
        JPanel controls = new JPanel(new BorderLayout(0,px(2)));
        content.setBorder(BorderFactory.createEmptyBorder(px(1),px(8),px(2),px(6)));
        JLabel heading = new JLabel(title);
        heading.setFont(heading.getFont().deriveFont(Font.BOLD,12f*scale));
        heading.setLabelFor(field);
        field.setText("");
        field.setColumns(6);
        field.setFont(field.getFont().deriveFont(13f*scale));
        field.setMargin(new Insets(0,px(3),0,px(3)));
        JButton submit = new JButton(create ? "Create" : "Enter");
        submit.setFont(submit.getFont().deriveFont(Font.BOLD,11f*scale));
        submit.setMargin(new Insets(0,px(4),0,px(4)));
        submit.addActionListener(e -> {
            char[] value = field.getPassword();
            try {
                if (create ? EditorPin.blank(value) : !EditorPin.matches(password,value)) {
                    heading.setText(create ? "Choose a PIN" : "Incorrect PIN");
                    field.selectAll();
                    field.requestFocusInWindow();
                    return;
                }
                if (create) password = EditorPin.create(value);
            } catch (java.security.GeneralSecurityException error) {
                heading.setText("PIN unavailable");
                return;
            } finally { java.util.Arrays.fill(value,'\0'); }
            field.setText("");
            dialog.dispose();
            extraTableRows = 0;
            showEditWindow();
        });
        controls.add(heading,BorderLayout.NORTH);
        JPanel row = new JPanel(new BorderLayout(px(4),0));
        row.add(field,BorderLayout.CENTER);
        row.add(submit,BorderLayout.EAST);
        if (create) {
            controls.add(row,BorderLayout.CENTER);
        } else {
            JPanel input = new JPanel(new GridBagLayout());
            GridBagConstraints cell = new GridBagConstraints();
            cell.weightx = 1;
            cell.fill = GridBagConstraints.HORIZONTAL;
            row.setPreferredSize(new Dimension(0,Math.max(18,px(21))));
            row.setMinimumSize(new Dimension(0,16));
            input.add(row,cell);
            controls.add(input,BorderLayout.CENTER);
        }
        content.add(controls,BorderLayout.CENTER);
        JComponent mark = new JComponent() {
            @Override protected void paintComponent(Graphics graphics) {
                Graphics2D g=(Graphics2D)graphics.create();
                try {
                    g.setRenderingHint(RenderingHints.KEY_INTERPOLATION,RenderingHints.VALUE_INTERPOLATION_BICUBIC);
                    int side=Math.min(getWidth(),getHeight());
                    g.drawImage(logo,(getWidth()-side)/2,(getHeight()-side)/2,side,side,this);
                } finally { g.dispose(); }
            }
        };
        mark.setName("pinLogo");
        mark.setPreferredSize(new Dimension(px(48),px(48)));
        content.add(mark,BorderLayout.EAST);
        dialog.setContentPane(content);
        dialog.getRootPane().setDefaultButton(submit);
        dialog.setAlwaysOnTop(true);
        dialog.pack();
        Insets frameInsets=dialog.getInsets();
        int minimumHeight=frameInsets.top+frameInsets.bottom+heading.getPreferredSize().height+
                Math.max(16,field.getFontMetrics(field.getFont()).getHeight()+2)+px(2)+px(1)+px(2);
        dialog.setSize(px(create ? 205 : 250),Math.max(px(80),minimumHeight));
        dialog.setLocationRelativeTo(isShowing() ? this : null);
        dialog.setVisible(true);
        field.requestFocusInWindow();
    }
    /**
     * Return the default layout for edit window panels
     *
     * @return
     */
    public GridBagLayout getEditPanelLayout() {
        GridBagLayout layout = new GridBagLayout();
        layout.columnWidths = new int[]{155, 220, 120, 120};
        layout.rowHeights = new int[]{40};
        layout.columnWeights = new double[]{0.2, 0.4, 0.2, 0.2};
        return layout;
    }

    /**
     * Return the default constraints for edit panel components
     *
     * @return
     */
    public GridBagConstraints getEditPanelComponentConstraints() {
        GridBagConstraints gbc = new GridBagConstraints();
        gbc.anchor = GridBagConstraints.WEST;
        gbc.insets = new Insets(0, 2, 2, 2);
        gbc.gridx = 0;
        gbc.gridy = 0;
        gbc.fill = GridBagConstraints.BOTH;
        return gbc;
    }

    private void sizeEditor(JScrollPane scroll) {
        if (editWindow.getWidth() != 0) return;
        editWindow.pack();
        Insets frameInsets = editWindow.getInsets(), border = scroll.getInsets();
        int sides = frameInsets.left + frameInsets.right;
        int minimum = sides + table.getPreferredSize().width + border.left + border.right
                + scroll.getVerticalScrollBar().getPreferredSize().width;
        editWindow.setMinimumSize(new Dimension(minimum,240));
        int width = Math.max(820, sides + buttonPanel.getLayout().preferredLayoutSize(buttonPanel).width);
        int height = Math.min(640,50 * (providerSecretPanels.size() + 1) + 95);
        editWindow.setSize(width,Math.max(240,height));
        editWindow.setLocationRelativeTo(null);
    }

    void refreshEditorRows() {
        table.revalidate();
        table.repaint();
        editWindow.validate();
        if (!providerSecretPanels.isEmpty()) {
            JPanel last = providerSecretPanels.get(providerSecretPanels.size()-1);
            last.scrollRectToVisible(new Rectangle(last.getSize()));
        }
    }

    /*
     * Renders the edit window
     */
    void addProviderRow(String provider, String secret, String prefix, String suffix) {
        JPanel panel = new JPanel(getEditPanelLayout());
        String[] names = {"provider", "secret", "pin", "suffix"};
        String[] values = {provider, secret, prefix, suffix};
        for (int col = 0; col < names.length; col++) {
            JTextField field = new JTextField();
            if (col == 0) {
                DefaultStyledDocument doc = new DefaultStyledDocument();
                doc.setDocumentFilter(new DocumentSizeFilter(256));
                field.setDocument(doc);
            }
            field.getDocument().putProperty(Document.TitleProperty, names[col]);
            // Let the shared column widths determine the layout, even for very long secrets.
            Dimension size = new Dimension(0, field.getPreferredSize().height);
            field.setPreferredSize(size);
            field.setMinimumSize(size);
            field.setText(values[col]);
            qr.bind(field);
            field.addKeyListener(new MyKeyListener(this));
            field.addFocusListener(this);
            GridBagConstraints constraints = getEditPanelComponentConstraints();
            constraints.gridx = col;
            panel.add(field, constraints);
            boxes.add(field);
        }
        table.add(panel);
        providerSecretPanels.add(panel);
    }

    void showEditWindow() {

        //rows = this.providerSecrets.size() + 1;
        //this.rows = this.providerSecrets.size() + 1;
        GridLayout layout = new GridLayout(0, 1);

        this.table.removeAll();
        this.providerSecretPanels = new ArrayList<JPanel>(0);
        editWindow.getContentPane().removeAll(); // reset window
        saveButton.removeMouseListener(this);
        addButton.removeMouseListener(this);
        minusButton.removeMouseListener(this);
        if (table.getKeyListeners().length > 0) {
            saveButton.removeKeyListener(saveButton.getKeyListeners()[0]);
            table.removeKeyListener(table.getKeyListeners()[0]);
            minusButton.removeKeyListener(minusButton.getKeyListeners()[0]);
            addButton.removeKeyListener(addButton.getKeyListeners()[0]);
        }

        this.table.setLayout(layout);

        JPanel labelPanel = new JPanel(getEditPanelLayout());
        for (String heading : new String[]{"Providers", "Secrets", "Prefix", "Suffix"}) {
            GridBagConstraints cell = getEditPanelComponentConstraints();
            cell.gridx = labelPanel.getComponentCount();
            JLabel label = new JLabel(heading);
            label.setBorder(BorderFactory.createEmptyBorder(0,3,0,0));
            labelPanel.add(label,cell);
        }
        this.table.add(labelPanel);

        this.boxes.clear();
        this.extraTableRows = 0;
        for (Map.Entry<String, String> entry : providerSecrets.entrySet()) {
            String provider = entry.getKey();
            if (!provider.trim().isEmpty()) {
                addProviderRow(provider, entry.getValue(), providerPins.getOrDefault(provider, ""), suffixes.getOrDefault(provider, ""));
            }
        }
        if (providerSecretPanels.isEmpty()) {
            addProviderRow("", "", "", "");
            this.extraTableRows = 1;
        }
        // Only scroll the fields. Keep row heights stable when the window grows.
        JPanel body = new JPanel(new BorderLayout());
        body.add(table,BorderLayout.NORTH);
        JScrollPane scroll = new JScrollPane(body,ScrollPaneConstants.VERTICAL_SCROLLBAR_AS_NEEDED,
                ScrollPaneConstants.HORIZONTAL_SCROLLBAR_NEVER);
        scroll.getVerticalScrollBar().setUnitIncrement(labelPanel.getPreferredSize().height);
        editWindow.setLayout(new BorderLayout());
        editWindow.add(scroll,BorderLayout.CENTER);
        addButtonPanel();
        sizeEditor(scroll);

        selectedPanel = null;
        minusButton.setEnabled(false);

        editWindow.setVisible(true);

    }

    private void clearPinFields() {
        replacementPin.setText("");
        repeatPin.setText("");
    }

    private void updatePinControls() {
        changePin.setSelected(false);
        changePin.setEnabled(!vault.keychain.isSelected());
        pinFields.setVisible(false);
        clearPinFields();
    }

    String pinForSave() throws java.security.GeneralSecurityException {
        if (!changePin.isSelected() || vault.keychain.isSelected()) return password;
        char[] first=replacementPin.getPassword(), second=repeatPin.getPassword();
        try {
            if (EditorPin.blank(first)) throw new IllegalArgumentException("Enter a new PIN.");
            if (!java.util.Arrays.equals(first,second)) throw new IllegalArgumentException("PINs do not match.");
            return EditorPin.create(first);
        } finally {
            java.util.Arrays.fill(first,'\0');
            java.util.Arrays.fill(second,'\0');
        }
    }

    public void addButtonPanel() {
        JPanel actions = new JPanel(new FlowLayout(FlowLayout.CENTER,3,0));
        JPanel options = new JPanel(new FlowLayout(FlowLayout.CENTER,3,0));
        // FlowLayout wraps its children but reports only the height of one line.
        buttonPanel = new JPanel(new FlowLayout(FlowLayout.CENTER,0,3)) {
            @Override public Dimension getPreferredSize() {
                Dimension size = super.getPreferredSize();
                if (editWindow.getContentPane().getWidth()<size.width)
                    size.height = actions.getPreferredSize().height + options.getPreferredSize().height + 9;
                return size;
            }
        };
        buttonPanel.add(actions);
        buttonPanel.add(options);
        actions.add(this.addButton);
        this.addButton.addMouseListener(this);
        actions.add(this.minusButton);
        this.minusButton.addMouseListener(this);
        JPanel confirm = new JPanel(new FlowLayout(FlowLayout.CENTER,6,4));
        confirm.add(saveButton);
        JButton cancel = new JButton("Cancel");
        cancel.addActionListener(e -> editWindow.dispose());
        confirm.add(cancel);
        vault.controls(actions);
        actions.add(changePin);
        updatePinControls();
        options.add(vault.keychain);
        qr.controls(options);
        for (JPanel group : new JPanel[]{actions,options,confirm})
            for (Component button : group.getComponents())
                if (button instanceof JButton) ((JButton)button).setMargin(new Insets(3,8,3,8));
        this.saveButton.addKeyListener(new MyKeyListener(this));
        this.table.addKeyListener(new MyKeyListener(this));
        this.minusButton.addKeyListener(new MyKeyListener(this));
        this.addButton.addKeyListener(new MyKeyListener(this));
        this.saveButton.addMouseListener(this);

        JPanel footer = new JPanel(new BorderLayout());
        footer.add(buttonPanel,BorderLayout.NORTH);
        footer.add(pinFields,BorderLayout.CENTER);
        footer.add(confirm,BorderLayout.SOUTH);
        editWindow.add(footer,BorderLayout.SOUTH);
        editWindow.getRootPane().setDefaultButton(saveButton);

    }

    public void addRow() {
        this.extraTableRows++;
        addProviderRow("", "", "", "");
        refreshEditorRows();
    }

    // Delete only the draft row. The live accounts change on successful Save.
    public void deleteRow() {
        if (selectedPanel==null || providerSecretPanels.size()<=1) return;
        table.remove(selectedPanel);
        providerSecretPanels.remove(selectedPanel);
        table.revalidate();
        table.repaint();
        this.selectedPanel = null;
    }

    /*
     * Iterates through the components in the providerSecretPanels and
     * sets the provderSecret values
     */
    Accounts fromEditor() {
        Accounts data = new Accounts();
        for (JPanel row : providerSecretPanels) {
            String[] fields = new String[4];
            for (int i=0; i<4; i++) fields[i] = ((JTextField)row.getComponent(i)).getText();
            String name = fields[0].trim();
            if (name.isEmpty() && (!fields[1].isEmpty() || !fields[2].isEmpty() || !fields[3].isEmpty()))
                throw new IllegalArgumentException("Missing account name");
            if (!name.isEmpty()) data.add(name,fields[1].trim(),fields[2],fields[3]);
        }
        return data;
    }

    private void applyAccounts(Accounts data) {
        providerSecrets.clear(); providerPins.clear(); suffixes.clear();
        data.entries.forEach((name,values) -> {
            providerSecrets.put(name,values[0]);
            providerPins.put(name,values[1]);
            suffixes.put(name,values[2]);
        });
        if (!providerSecrets.containsKey(currentProvider)) currentProvider = providerSecrets.keySet().iterator().next();
        rows = providerSecrets.size();
    }

    public boolean save() {
        try {
            Accounts data = fromEditor();
            if (data.entries.isEmpty()) throw new IOException();
            boolean target = vault.keychain.isSelected();
            String nextPin;
            try { nextPin=pinForSave(); }
            catch (IllegalArgumentException invalid) {
                JOptionPane.showMessageDialog(editWindow, invalid.getMessage(),"Change PIN",JOptionPane.WARNING_MESSAGE);
                replacementPin.requestFocusInWindow();
                return false;
            }
            byte[] bytes = data.encode(nextPin);
            String prompt = target
                ? "Use macOS authentication for Edit? The current PIN will be retained for file mode.\n"
                  + "Existing local files will remain on disk."
                : "Switch to the app PIN for Edit? The Keychain copy will remain.\n"
                  + "Existing files will be backed up in your home folder.\n"
                  + "The PIN does not encrypt the local files.";
            if (target != useKeychain && JOptionPane.showConfirmDialog(editWindow, prompt,
                "Storage", JOptionPane.OK_CANCEL_OPTION) != JOptionPane.OK_OPTION) return false;
            if (target) {
                Keychain.save(bytes,!useKeychain);
                if (!useKeychain) java.nio.file.Files.createFile(marker().toPath());
            } else if (useKeychain) {
                switchToFiles(bytes);
            } else {
                writeFile(bytes);
            }
            password = nextPin;
            updatePinControls();
            useKeychain = target;
            applyAccounts(data);
            currcode = null;
            updateName(0);
            vault.rebuild();
            return true;
        } catch (Exception e) {
            JOptionPane.showMessageDialog(editWindow,"Save failed. Check names, storage access and existing destination files.");
            return false;
        }
    }
    /*
     * Increments the provider to the next one in the list and
     * then updates the button and code field when x = 1
     * Otherwise, just repaints the image
     */
    public void updateName(int x) {

        //Get the next provider from the set and set it to currentProvider
        if (x == 1) {
            boolean nextprovider = false;
            String[] providers = this.providerSecrets.keySet().toArray(new String[this.providerSecrets.size()]);
            for (int i = 0; i < providers.length; i++) {
                if (nextprovider) {
                    this.currentProvider = providers[i];
                    nextprovider = false;
                } else {
                    if (providers[i].equals(this.currentProvider)) {
                        nextprovider = true;

                        //If this is the last one in the iteration, then
                        //set to the first element of the list
                        if (i == providers.length - 1) {
                            this.currentProvider = providers[0];
                        }
                    }
                }
            }
        }

        shownextcode = false;
        currcode = null;
        codeField.setText("--- ---");
        String currentSecret = this.providerSecrets.get(this.currentProvider);

        // If it's DUMMY-SECRET, then display dashes
        if (currentSecret.equals(this.defaultSecret) || currentSecret.equals("")) {
            this.nameButton.setText("Edit Secrets");
            this.codeField.setText("--- ---");
            this.setSecret("");
        } else {
            this.nameButton.setText(this.currentProvider);
            this.setSecret(currentSecret);
        }
        refreshDisplay();
        vault.updateSelection();
    }

    public void editPasswordCheck() {
        if (authorizingEditor || editWindow.isVisible() || frame.isVisible() || firstFrame.isVisible()) return;
        if (!useKeychain) {
            showPin(frame,pass,false);
            return;
        }
        authorizingEditor = true;
        new SwingWorker<Boolean,Void>() {
            @Override protected Boolean doInBackground() throws IOException {
                return Keychain.authorizeEditor();
            }
            @Override protected void done() {
                try {
                    if (get() && useKeychain && isShowing()) showEditWindow();
                } catch (InterruptedException e) {
                    Thread.currentThread().interrupt();
                } catch (java.util.concurrent.ExecutionException e) {
                    JOptionPane.showMessageDialog(AuthenticatorGUI.this,
                            "macOS authentication is unavailable. The editor remains locked.",
                            "jAuthX",JOptionPane.ERROR_MESSAGE);
                } finally {
                    authorizingEditor = false;
                }
            }
        }.execute();
    }

    public void editPasswordCheck2() { editPasswordCheck(); }
    // fills the arrays with the stored values of providers and secrets
    public void arrayFill(String decrypted) {

        ArrayList<String> lines = new ArrayList<String>(0);

        this.rows = Integer.parseInt(decrypted.substring(0, decrypted.indexOf("+")));
        decrypted = decrypted.substring(decrypted.indexOf("+") + 1);
        for (int i = 0; i <= this.rows; i++) {
            lines.add(decrypted.substring(0, decrypted.indexOf("+")));
            decrypted = decrypted.substring(decrypted.indexOf("+") + 1);
        }

        if (lines.size() != 0) {
            this.password = lines.get(0);
        }
        if (this.password != null && this.password.equals("")) {
            this.setPassword();
        }
        for (int i = 1; i < lines.size(); i++) {
            String line = lines.get(i);
            String[] parts = line.split(Pattern.quote("*"), 3); // Split on period.
            String provider = parts[0].trim();
            String secret = parts[1].trim();
            String pin = (parts.length > 2) ? parts[2].trim() : "";
            if (!provider.equals("")) {
                this.providerSecrets.put(provider, secret);
                this.providerPins.put(provider, pin);
            }
        }
        this.rows = this.providerSecrets.size();
    }

    private void componentInit() {
        noFocusBackgroundColor = UIManager.getColor("Panel.background");
        focusBackgroundColor = Color.LIGHT_GRAY;
        setLayout(null);

        for (JLabel item : new JLabel[]{nameButton,nextButton,closeLabel,editButton,all}) {

            item.setForeground(BEZEL_TEXT);
            item.setVerticalAlignment(SwingConstants.CENTER);
            add(item);
        }
        nameButton.putClientProperty("html.disable",Boolean.TRUE);
        nameButton.setToolTipText(nameButton.getText().trim());
        nameButton.addPropertyChangeListener("text",e -> nameButton.setToolTipText(nameButton.getText().trim()));
        nextButton.setText(">");
        closeLabel.setText("x");
        for (JLabel item : new JLabel[]{nextButton,closeLabel}) {
            item.setHorizontalAlignment(SwingConstants.CENTER);

        }

        codeField.setHorizontalAlignment(SwingConstants.CENTER);
        add(codeField);
        copyLabel.setForeground(Color.BLACK);

        for (JLabel item : new JLabel[]{copyLabel,nextLabel}) {

            item.setHorizontalAlignment(SwingConstants.CENTER);
            add(item);
        }

        progressLabel.setForeground(Color.BLACK);
        progressLabel.setHorizontalAlignment(SwingConstants.LEFT);
        add(progressLabel);
        for (JLabel item : new JLabel[]{copyLabel,nextLabel,editButton,nextButton,closeLabel,all})
            item.setCursor(Cursor.getPredefinedCursor(Cursor.HAND_CURSOR));
        for (JLabel item : new JLabel[]{copyLabel,nextLabel,editButton,nextButton,closeLabel})
            item.addMouseListener(this);
        copyLabel.setToolTipText("Copy code");
        nextLabel.setToolTipText("Preview next code");
        editButton.setToolTipText("Edit secrets");
        nextButton.setToolTipText("Next account");
        closeLabel.setToolTipText("Exit");
        MouseAdapter bezelHover = new MouseAdapter() {
            @Override public void mouseEntered(MouseEvent e) { e.getComponent().setForeground(BEZEL_HOVER); }
            @Override public void mouseExited(MouseEvent e) { e.getComponent().setForeground(BEZEL_TEXT); }
        };
        for (JLabel control : new JLabel[]{editButton,all,nextButton})
            control.addMouseListener(bezelHover);
        all.addMouseListener(new MouseAdapter() {
            public void mouseClicked(MouseEvent event) {
                if (!SwingUtilities.isLeftMouseButton(event) || event.isPopupTrigger()) return;
                vault.toggle();
            }
        });
        add(grip);
        grip.setCursor(Cursor.getPredefinedCursor(Cursor.SE_RESIZE_CURSOR));
        grip.setToolTipText("Drag to resize · Right-click for size");
        MouseAdapter resize = new MouseAdapter() {
            private int initial, startX, startY;
            private boolean active;
            @Override public void mousePressed(MouseEvent e) {
                active = SwingUtilities.isLeftMouseButton(e) && !e.isPopupTrigger();
                initial = zoom;
                startX = e.getXOnScreen();
                startY = e.getYOnScreen();
            }
            @Override public void mouseDragged(MouseEvent e) {
                if (!active) return;
                int dx = e.getXOnScreen()-startX, dy = e.getYOnScreen()-startY;
                double change = Math.abs(dx)>=Math.abs(dy) ? dx/ASPECT : dy;
                int delta = (int)Math.round(change*100.0/BASE_HEIGHT);
                setZoom(initial+delta,false);
            }
            @Override public void mouseReleased(MouseEvent e) {
                if (active) setZoom(zoom,true);
                active = false;
            }
        };
        grip.addMouseListener(resize);
        grip.addMouseMotionListener(resize);
        JPopupMenu sizes = new JPopupMenu();
        for (int percent : new int[]{100,125,150,175,200}) {
            JMenuItem item = sizes.add(percent==100 ? "100% (minimum)" : percent+"%");
            item.addActionListener(e -> setZoom(percent,true));
        }
        setComponentPopupMenu(sizes);
        for (Component child : getComponents()) ((JComponent)child).setInheritsPopupMenu(true);
        setZoom(zoom,false);
        Counter cd = new Counter();
        refreshDisplay();
        cd.addActionListener(this);
        cd.start();
    }

    void setExpanded(boolean expanded) { all.setText(expanded ? "Hide ▴" : "Show ▾"); }

    private int readZoom() {
        int saved = 100;
        try {
            java.nio.file.Path path = sizeFile();
            if (java.nio.file.Files.isRegularFile(path) && java.nio.file.Files.size(path)<10)
                saved = Integer.parseInt(java.nio.file.Files.readString(path).trim());
        } catch (IOException | NumberFormatException ignored) {}
        return Math.max(100,Math.min(200,saved));
    }

    private java.nio.file.Path sizeFile() {
        return getStorageDirectory().toPath().resolve(".jauthx-zoom");
    }

    static Font codeFont(int size) {
        String family=System.getProperty("os.name").startsWith("Mac") ? "Menlo" : "Consolas";
        Font face=new Font(family,Font.BOLD,size);
        return face.getFamily().equalsIgnoreCase(family) ? face : new Font(Font.MONOSPACED,Font.BOLD,size);
    }

    private static Dimension compactSize(int height) {
        // Derive width from the final height so rounding the minimum never changes the artwork ratio.
        return new Dimension((int)Math.round(height*ASPECT),height);
    }

    void setZoom(int percent, boolean persist) {
        zoom = Math.max(100,Math.min(200,percent));
        int height = px(BASE_HEIGHT);
        setMinimumSize(compactSize(BASE_HEIGHT));
        setPreferredSize(compactSize(height));
        float scale = (float)height/ART_HEIGHT;
        Font label = new Font("Monospace", Font.BOLD, 16).deriveFont(16f*scale);
        for (JLabel item : new JLabel[]{nameButton,editButton,all,closeLabel,nextButton})
            item.setFont(label);
        codeField.setFont(font.deriveFont(64f*scale));
        copyLabel.setFont(font.deriveFont(26f*scale));
        nextLabel.setFont(copyLabel.getFont());
        progressLabel.setFont(font.deriveFont(40f*scale));
        vault.resizeList();
        Window window = SwingUtilities.getWindowAncestor(this);
        if (window!=null) {
            window.pack();
            if (persist) {
                GraphicsConfiguration gc = window.getGraphicsConfiguration();
                Rectangle r = gc.getBounds();
                Insets in = Toolkit.getDefaultToolkit().getScreenInsets(gc);
                window.setLocation(Math.max(r.x+in.left,Math.min(window.getX(),r.x+r.width-in.right-window.getWidth())),
                        Math.max(r.y+in.top,Math.min(window.getY(),r.y+r.height-in.bottom-window.getHeight())));
            }
        }
        repaint();
        if (persist) {
            try { java.nio.file.Files.writeString(sizeFile(),Integer.toString(zoom)); }
            catch (IOException e) { grip.setToolTipText("Cannot save window size"); }
        }
    }

    private void place(JComponent item,int x,int y,int right,int bottom) {
        int left=(int)Math.round(refX(x)), top=(int)Math.round(refY(y));
        item.setBounds(left,top,(int)Math.round(refX(right))-left,(int)Math.round(refY(bottom))-top);
    }

    @Override public void doLayout() {
        place(nameButton,13,0,234,19);
        place(nextButton,235,0,277,19);
        place(closeLabel,318,0,350,19);
        place(codeField,16,26,249,87);
        place(copyLabel,251,25,330,55);
        place(nextLabel,251,55,330,85);
        place(progressLabel,25,87,322,100);
        place(all,13,100,105,119);
        place(editButton,250,100,307,119);
        place(grip,330,101,350,120);
    }

    @Override
    public void paintComponent(Graphics g) {
        super.paintComponent(g);
        Graphics2D lcd = (Graphics2D) g.create();
        try {
            lcd.setRenderingHint(RenderingHints.KEY_INTERPOLATION,RenderingHints.VALUE_INTERPOLATION_BICUBIC);
            lcd.drawImage(image,0,0,getWidth(),getHeight(),this);
            if (!"--- ---".equals(codeField.getText())) {
                lcd.scale(getWidth()/(double)ART_WIDTH,getHeight()/(double)ART_HEIGHT);
                lcd.setRenderingHint(RenderingHints.KEY_ANTIALIASING,RenderingHints.VALUE_ANTIALIAS_ON);
                lcd.setColor(codeField.getForeground());
                final double centerY=38+42-10/2.0;
                if (!providerPins.getOrDefault(currentProvider,"").isEmpty()) drawAsterisk(lcd,26,centerY,10);
                if (!suffixes.getOrDefault(currentProvider,"").isEmpty()) drawAsterisk(lcd,245,centerY,10);
            }
        } finally {
            lcd.dispose();
        }
    }

    static void drawAsterisk(Graphics2D graphics,double x,double y,double size) {
        Graphics2D g=(Graphics2D)graphics.create();
        try {
            g.translate(x,y);
            g.scale(size/10,size/10);
            g.setRenderingHint(RenderingHints.KEY_ANTIALIASING,RenderingHints.VALUE_ANTIALIAS_ON);
            g.setRenderingHint(RenderingHints.KEY_STROKE_CONTROL,RenderingHints.VALUE_STROKE_PURE);
            g.setStroke(new BasicStroke(1.8f,BasicStroke.CAP_ROUND,BasicStroke.JOIN_ROUND));
            g.drawLine(0,-4,0,4);
            g.drawLine(-4,-2,4,2);
            g.drawLine(-4,2,4,-2);
        } finally { g.dispose(); }
    }
    public void mouseEntered(MouseEvent evt) {
        if (evt.getSource() == copyLabel) {
            copyLabel.setForeground(Color.BLUE);
        }
        if (evt.getSource() == nextLabel) {
            nextLabel.setForeground(Color.BLUE);
        }
        if (evt.getSource() == closeLabel) {
            closeLabel.setForeground(Color.BLUE);
        }
    }

    public void mouseExited(MouseEvent evt) {
        if (evt.getSource() == copyLabel) {
            copyLabel.setForeground(Color.BLACK);
        }
        if (evt.getSource() == nextLabel) {
            nextLabel.setForeground(codeField.getForeground());
        }
        if (evt.getSource() == closeLabel) {
            closeLabel.setForeground(BEZEL_TEXT);
        }
    }

    public void mouseClicked(MouseEvent evt) {
        if (!SwingUtilities.isLeftMouseButton(evt) || evt.isPopupTrigger()) return;
        if (evt.getSource() == closeLabel) {
            if (editWindow.isVisible() && !save()) return;
            System.exit(0);
        }
    }

    public void mouseDragged(MouseEvent evt) {
    }

    public void mousePressed(MouseEvent evt) {
        if (!SwingUtilities.isLeftMouseButton(evt) || evt.isPopupTrigger()) return;

        // Copies the code to the clipboard when the copy label is clicked
        if (evt.getSource() == copyLabel) {

            vault.copy(currentProvider, getNewCode());
            copyLabel.setForeground(this.darkred);

        } else if (evt.getSource() == nextLabel) {

            this.shownextcode = !this.shownextcode;

            if (this.shownextcode) {
                nextLabel.setForeground(this.darkred);
            } else {
                nextLabel.setForeground(Color.black);
            }
            refreshDisplay();

        } else if (evt.getSource() == editButton && !firstFrame.isVisible()) {
            editPasswordCheck();
        } else if (evt.getSource() == nextButton) {
            // cycles through providers
            updateName(1);
        } else if (evt.getSource() == addButton) {
            addRow();
        } else if (evt.getSource() == saveButton) {
            if (save()) editWindow.dispose();
        } else if (evt.getSource() == minusButton) {
            deleteRow();
        } else if (editWindow.isVisible()) {
            for (int i = 0; i < this.providerSecrets.size() - 1; i++) {
//			for (int i = 0; i < rows - 1; i++) {
                if (buttons.get(i) != null && evt.getSource() == buttons.get(i)) {
                    placeInBoxes = i * 4;
                    deleteRow();
                }
            }
        }
    }

    public void mouseMoved(MouseEvent evt) {
    }

    public void mouseReleased(MouseEvent evt) {
        if (evt.getSource() == copyLabel) {
            Timer reset = new Timer(300,e -> copyLabel.setForeground(Color.BLACK));
            reset.setRepeats(false);
            reset.start();
        }
    }

	/*
     * Focus listeners for text boxes.  These are used to activate the "minus" button
	 * and control the removal of panels
	 */

    public void focusGained(FocusEvent e) {
        JPanel panel = (JPanel) e.getComponent().getParent();
        panel.setBackground(this.focusBackgroundColor);
        this.minusButton.setEnabled(providerSecretPanels.size()>1);
        this.selectedPanel = panel;
    }

    public void focusLost(FocusEvent e) {
        JPanel panel = (JPanel) e.getComponent().getParent();
        panel.setBackground(this.noFocusBackgroundColor);
        this.minusButton.setEnabled(false);
        this.selectedPanel = null;
    }

    /*
     * Returns the next value for the current secret
     */
    public String getNewCode() {
        if (pcg != null && !this.providerSecrets.get(this.currentProvider).equals("")) {
            try {
                if (this.shownextcode) {
                    return pcg.generateNextTimeoutCode();
                } else {
                    return pcg.generateTimeoutCode();
                }
            } catch (java.security.GeneralSecurityException ex) {
            }
        }
        return "";
    }

    /*
     * Returns the current value for the current secret
     */
    public String getCurrentCode() {
        return this.currcode;
    }

    public void actionPerformed(ActionEvent e) {
        if (e.getSource() instanceof Counter) refreshDisplay();
    }

    private void refreshDisplay() {
        String value = pcg == null || defaultSecret.equals(providerSecrets.get(currentProvider))
                ? "" : getNewCode();
        String digits = value.length()==6 ? value : "------";
        codeField.setForeground(shownextcode ? darkred : Color.BLACK);
        nextLabel.setForeground(codeField.getForeground());
        codeField.setText(digits.substring(0,3)+" "+digits.substring(3));
        repaint();
        currcode = value;
        progressLabel.setText("-".repeat(15-(int)(System.currentTimeMillis()%30000/2000)));
    }
    public static String getSecret(String[] args, Icon icon) {

        try {
            // Gets the secret from a number of places.

            String homedir = System.getProperty("user.home");

            // Command line first

            if (args.length > 0 && args[0].indexOf("-secret=") == 0) {
                return args[0].substring(8);
            }

            if (args.length > 0) {
                String secretfile = args[0];

                byte[] buffer = new byte[(int) new File(secretfile).length()];
                BufferedInputStream f = new BufferedInputStream(new FileInputStream(secretfile));
                f.read(buffer);
                f.close();
                return new String(buffer);
            }

            // Jar file next

            // Read the .JAuth.rc file
            if (new File(homedir + File.separator + ".JAuth.rc").exists()) {
                String secretfile = homedir + File.separator + ".JAuth.rc";

                FileInputStream fstream = new FileInputStream(secretfile);
                DataInputStream in = new DataInputStream(fstream);
                BufferedReader br = new BufferedReader(new InputStreamReader(in));
                String strLine;

                while ((strLine = br.readLine()) != null) {
                    if (strLine.indexOf("secret=") == 0) {
                        return strLine.substring(7);
                    }
                }
                br.close();
            }

            if (new File(homedir + File.separator + ".google_authenticator").exists()) {

                String secretfile = homedir + File.separator + ".google_authenticator";

                byte[] buffer = new byte[(int) new File(secretfile).length()];
                BufferedInputStream f = new BufferedInputStream(new FileInputStream(secretfile));
                f.read(buffer);
                f.close();
                return new String(buffer);

            }

            // JOptionPane.showMessageDialog(null, "Installer secret is " +
            // secret);

            String secret = (String) JOptionPane.showInputDialog(null, "Enter secret key: ", "Enter secret key",
                    JOptionPane.PLAIN_MESSAGE, null, null, "");

            String secretfile = homedir + File.separator + ".JAuth.rc";

            try {
                BufferedWriter f = new BufferedWriter(new FileWriter(new File(secretfile)));
                f.write("secret=" + secret);
                f.newLine();
                f.close();
                return secret;
            } catch (IOException e) {
                JOptionPane.showMessageDialog(null, "Error writing secret string to [" + secretfile + "]",
                        "JAuth Error", JOptionPane.ERROR_MESSAGE);
                e.printStackTrace();
                System.exit(0);
            }

        } catch (Exception e) {

            JOptionPane.showMessageDialog(null, "Error reading secret string.");
            e.printStackTrace();
            System.exit(0);

        }
        return "";
    }

    private KeyStore createKeyStore(String fileName, String pw) throws Exception {
        File file = new File(fileName);

        final KeyStore keyStore = KeyStore.getInstance("JCEKS");
        if (file.exists()) {
            try (InputStream in = new FileInputStream(file)) { keyStore.load(in, pw.toCharArray()); }
        } else {
            keyStore.load(null, null);

        }

        return keyStore;
    }

    // Keep Keychain active until the new pair has been read back successfully.
    void switchToFiles(byte[] bytes) throws Exception {
        Path home = getStorageDirectory().toPath();
        Path key = home.resolve("JAuthX_KS"), save = home.resolve("JAuthX_Save");
        if (!useKeychain || !Files.isRegularFile(marker().toPath(),LinkOption.NOFOLLOW_LINKS)
                || password.isBlank()) throw new IOException("Cannot switch storage");
        for (Path p : new Path[]{key,save})
            if (!Files.notExists(p,LinkOption.NOFOLLOW_LINKS) && !Files.isRegularFile(p,LinkOption.NOFOLLOW_LINKS))
                throw new IOException("Invalid file destination");
        if (Files.exists(key) || Files.exists(save)) {
            Path backup = Files.createTempDirectory(home,".jauthx-backup-");
            for (Path p : new Path[]{key,save})
                if (Files.exists(p)) Files.move(p,backup.resolve(p.getFileName()));
        }
        writeFile(bytes);
        byte[] stored = readFile(key.toFile(),save.toFile(),false);
        try {
            if (!java.util.Arrays.equals(bytes,stored)) throw new IOException("File verification failed");
        } finally { java.util.Arrays.fill(stored,(byte)0); }
        Files.delete(marker().toPath());
    }

    private void writeFile(byte[] bytes) throws Exception {
        File key = new File(getKeyStoreFileName());
        File save = new File(getStorageDirectory(),"JAuthX_Save");
        KeyStore ks = createKeyStore(key.getPath(), "javaci123");
        SecretKey secret;
        if (ks.containsAlias("MySecretKey")) {
            secret = ((KeyStore.SecretKeyEntry)ks.getEntry("MySecretKey",keyPassword)).getSecretKey();
        } else {
            if (save.exists()) throw new IOException();
            secret = KeyGenerator.getInstance("AES").generateKey();
            ks.setEntry("MySecretKey",new KeyStore.SecretKeyEntry(secret),keyPassword);
            Path tempKey = Files.createTempFile(key.toPath().getParent(),"jax-key-", ".tmp");
            try {
                try (OutputStream out = Files.newOutputStream(tempKey)) { ks.store(out,"javaci123".toCharArray()); }
                Files.move(tempKey,key.toPath());
            } finally { Files.deleteIfExists(tempKey); }
        }
        byte[] nonce = new byte[12];
        new java.security.SecureRandom().nextBytes(nonce);
        Cipher cipher = fileCipher(secret,nonce,Cipher.ENCRYPT_MODE);
        byte[] encrypted = cipher.doFinal(bytes);
        java.nio.file.Path temp = java.nio.file.Files.createTempFile(getStorageDirectory().toPath(),"jax",".tmp");
        try {
            try (DataOutputStream out = new DataOutputStream(new FileOutputStream(temp.toFile()))) {
                out.writeInt(0x4a415832); out.write(nonce); out.write(encrypted);
            }
            java.nio.file.Files.move(temp,save.toPath(),java.nio.file.StandardCopyOption.ATOMIC_MOVE,
                java.nio.file.StandardCopyOption.REPLACE_EXISTING);
        } finally { java.nio.file.Files.deleteIfExists(temp); }
    }

    private Cipher fileCipher(SecretKey key, byte[] nonce, int mode) throws Exception {
        byte[] raw = java.security.MessageDigest.getInstance("SHA-256").digest(key.getEncoded());
        Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
        cipher.init(mode,new SecretKeySpec(raw,"AES"),new javax.crypto.spec.GCMParameterSpec(128,nonce));
        return cipher;
    }

    private void decodeAccounts(byte[] bytes) throws IOException {
        Accounts data = new Accounts();
        password = data.decode(bytes);
        applyAccounts(data);
    }
    private void saveDecrypt() {
        if (marker().exists()) {
            try {
                decodeAccounts(Keychain.load());
                useKeychain = true;
                return;
            } catch (Exception e) { throw new IllegalStateException("Cannot open macOS Keychain.", e); }
        }
        File save = new File(getStorageDirectory(), "JAuthX_Save");
        File keyStoreFile = new File(getKeyStoreFileName());
        if (java.nio.file.Files.notExists(save.toPath()) && java.nio.file.Files.notExists(keyStoreFile.toPath())) {
            save = new File(getStorageDirectory(),"JAuth_Save");
            keyStoreFile = new File(getStorageDirectory(),"JAuth_KS");
        }
        if (java.nio.file.Files.notExists(save.toPath()) && java.nio.file.Files.notExists(keyStoreFile.toPath())) {
            this.password = "";
            this.providerSecrets.put(this.defaultProvider, this.defaultSecret);
            return;
        }
        try {
            byte[] bytes = readFile(keyStoreFile,save,true);
            if (bytes!=null) decodeAccounts(bytes);
        } catch (Exception e) {
            throw new IllegalStateException("Cannot open saved accounts. Check the matching keystore. No files were changed.", e);
        }
    }

    private byte[] readFile(File keyStoreFile, File save, boolean allowLegacy) throws Exception {
        if (!keyStoreFile.isFile()) throw new IOException("Missing JAuth_KS");
        byte[] s = Files.readAllBytes(save.toPath());
        KeyStore keyStore = createKeyStore(keyStoreFile.getAbsolutePath(), "javaci123");
        KeyStore.Entry entry = keyStore.getEntry(keyStore.aliases().nextElement(), keyPassword);
        SecretKey key = ((KeyStore.SecretKeyEntry) entry).getSecretKey();
        if (s.length >= 32 && java.nio.ByteBuffer.wrap(s).getInt()==0x4a415832)
            return fileCipher(key,java.util.Arrays.copyOfRange(s,4,16),
                    Cipher.DECRYPT_MODE).doFinal(s,16,s.length-16);
        if (!allowLegacy) throw new IOException("Unexpected file format");
        Cipher legacy = Cipher.getInstance("DESede/CBC/PKCS5Padding");
        legacy.init(Cipher.DECRYPT_MODE,key,new IvParameterSpec(iv));
        arrayFill(new String(legacy.doFinal(s)));
        return null;
    }

    public static void main(String[] args) {
        try {
            //UIManager.setLookAndFeel("javax.swing.plaf.metal.MetalLookAndFeel");
            UIManager.setLookAndFeel(UIManager.getSystemLookAndFeelClassName());
        } catch (Exception e) {
            e.printStackTrace();
        }

        String secretfile = "";

        Image image = null;
        Font font = null;
        Image icon = null;

        try {

            InputStream imagestream = AuthenticatorGUI.class.getResourceAsStream("logo/lcd3.png");
            InputStream iconstream = AuthenticatorGUI.class.getResourceAsStream("logo/logo48.png");

            // secret = (String)Variables.getInstallerVariable("secret");

            try (InputStream lcd = AuthenticatorGUI.class.getResourceAsStream("fonts/digital.ttf")) {
                font = Font.createFont(Font.TRUETYPE_FONT, lcd);
            }
            image = ImageIO.read(imagestream);
            icon = ImageIO.read(iconstream);

            // initPass = AuthenticatorGUI.getPassword();

            // JOptionPane.showMessageDialog(null, "Secret is " + secret);

        } catch (Exception e) {
            JOptionPane.showMessageDialog(null,
                    "Error reading secret string. This should be contained in [" + secretfile + "]", "JAuth Error",
                    JOptionPane.ERROR_MESSAGE);
            e.printStackTrace();
            System.exit(0);
        }

        try {

			/*
             * if (Class.forName("com.apple.eawt.Application",false,null)!=
			 * null) { com.apple.eawt.Application app =
			 * com.apple.eawt.Application.getApplication();
			 * app.setDockIconImage(icon); app.setAboutHandler(new
			 * JAuthAboutHandler(icon)); }
			 */

            Dimension dim = Toolkit.getDefaultToolkit().getScreenSize();
            AuthenticatorGUI gui = new AuthenticatorGUI(image, font);
            // Explicit upgrade of a retained Keychain copy while files are active.
            // Never print account names or credentials, or change the selected mode.
            if (args.length==1 && "--migrate-keychain".equals(args[0])) {
                try {
                    byte[] migrated=Keychain.load();
                    Accounts current=new Accounts();
                    gui.providerSecrets.forEach((name,secret) -> current.add(name,secret,
                            gui.providerPins.getOrDefault(name,""),gui.suffixes.getOrDefault(name,"")));
                    boolean equal=java.util.Arrays.equals(migrated,current.encode(gui.password));
                    System.out.println("Keychain v2 verified. Active data matches: "+equal);
                } catch (IOException | RuntimeException e) {
                    System.err.println("Keychain migration failed. Check access and existing entries.");
                    System.exit(1);
                }
                System.exit(0);
            }
            AuthenticatorFrame jf = new AuthenticatorFrame();

            gui.addMouseMotionListener(jf);
            gui.addMouseListener(jf);
            // new Application().setDockIconImage(image);

            jf.setIconImage(icon);
            jf.setUndecorated(true);
            jf.setResizable(false);
            gui.nameButton.addMouseListener(jf);
            gui.nameButton.addMouseMotionListener(jf);
            jf.add(gui);
            jf.setMinimumSize(gui.getMinimumSize());
            jf.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
            jf.pack();

            jf.setLocation(Math.max(0,dim.width - jf.getWidth() - 50), 30);

            jf.setVisible(true);
        } catch (Exception e) {
            JOptionPane.showMessageDialog(null, e instanceof IllegalStateException ? e.getMessage() : "Error creating GUI", "JAuth Error", JOptionPane.ERROR_MESSAGE);
            System.exit(0);
        }
    }
}

/*
 * class JAuthAboutHandler implements com.apple.eawt.AboutHandler { Image icon;
 * ImageIcon imageicon;
 *
 * public JAuthAboutHandler(Image icon) { this.icon = icon; this.imageicon = new
 * ImageIcon(this.icon); }
 *
 * public void handleAbout(com.apple.eawt.AppEvent.AboutEvent e) { String
 * version = AuthenticatorGUI.class.getPackage().getImplementationVersion();
 * String title = AuthenticatorGUI.class.getPackage().getImplementationTitle();
 * String aboutGreeting = "JAuth OpenAuth desktop client version "+version;
 * JOptionPane.showMessageDialog(null,aboutGreeting,"JAuth",JOptionPane.
 * INFORMATION_MESSAGE,imageicon); }
 *
 *
 * }
 */
class Counter extends Thread {
    public ActionListener l;
    public int time = 0;

    public void addActionListener(ActionListener l) {
        this.l = l;
    }

    public void run() {
        while (true) {
            try {
                Thread.sleep(2000);
                time += 2000;

                SwingUtilities.invokeLater(() -> l.actionPerformed(new ActionEvent(this,time,String.valueOf(time))));
            } catch (InterruptedException e) {
                e.printStackTrace();
            }
        }
    }
}

class AuthenticatorFrame extends JFrame implements MouseListener, MouseMotionListener {
    int positionx;
    int positiony;

    int x1;
    int y1;

    int x2;
    int y2;

    public void mouseDragged(MouseEvent evt) {
        if (!SwingUtilities.isLeftMouseButton(evt)) return;
        this.positionx = evt.getXOnScreen();
        this.positiony = evt.getYOnScreen();

        if (this.positionx > this.x1) {

            this.x2 = this.positionx - this.x1;
            this.setLocation(this.getX() + this.x2, this.getY());

        } else if (this.positionx < this.x1) {

            this.x2 = this.x1 - this.positionx;
            this.setLocation(this.getX() - this.x2, this.getY());

        }

        if (this.positiony > this.y1) {

            this.y2 = this.positiony - this.y1;
            this.setLocation(this.getX(), this.getY() + this.y2);

        } else if (this.positiony < this.y1) {

            this.y2 = this.y1 - this.positiony;
            this.setLocation(this.getX(), this.getY() - this.y2);

        }

        this.x1 = this.positionx;
        this.y1 = this.positiony;

    }

    public void mousePressed(MouseEvent evt) {
        if (!SwingUtilities.isLeftMouseButton(evt) || evt.isPopupTrigger()) return;
        this.x1 = evt.getXOnScreen();
        this.y1 = evt.getYOnScreen();
    }

    public void mouseEntered(MouseEvent evt) {
    }

    public void mouseExited(MouseEvent evt) {
    }

    public void mouseClicked(MouseEvent evt) {
        if (!SwingUtilities.isLeftMouseButton(evt) || evt.isPopupTrigger()) return;
    }

    public void mouseReleased(MouseEvent evt) {
    }

    public void mouseMoved(MouseEvent evt) {
    }
}
