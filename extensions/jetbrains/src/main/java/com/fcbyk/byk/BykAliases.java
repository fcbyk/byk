package com.fcbyk.byk;

import com.intellij.json.psi.JsonArray;
import com.intellij.json.psi.JsonFile;
import com.intellij.json.psi.JsonNumberLiteral;
import com.intellij.json.psi.JsonObject;
import com.intellij.json.psi.JsonProperty;
import com.intellij.json.psi.JsonStringLiteral;
import com.intellij.json.psi.JsonValue;
import com.intellij.openapi.util.text.StringUtil;
import com.intellij.psi.PsiElement;
import com.intellij.psi.util.PsiTreeUtil;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/** Reads runnable aliases and their addresses out of a byk alias file's JSON PSI. */
final class BykAliases {

    record Address(String filePath, List<String> words) {
        /** Display form — the alias path itself, e.g. {@code run dev}. */
        String label() {
            return String.join(" ", words);
        }
    }

    record Hit(Address address, JsonValue value) {}

    record Item(String label, String description, Address address) {}

    record RawCommand(String command, List<String> argv, String cwd, String mode) {}

    private static final String SUFFIX = ".byk.json";

    /** Reserved metadata fields; ordinary alias keys may start with `-`. */
    private static final Set<String> METADATA_KEYS = Set.of(
            "--cmd", "--cwd", "--mode", "--desc", "--private",
            "--clone", "--recursive", "--paths", "--var");

    private BykAliases() {}

    static boolean isMetadataKey(String name) {
        return name != null && METADATA_KEYS.contains(name);
    }

    /**
     * The alias file path when its name is usable, or null otherwise.
     *
     * {@code alias.run} / {@code alias.resolve} address a file by its path, so
     * the path is passed straight through; the filename rule only decides
     * whether the CLI can load the file at all.
     */
    static String addressPath(String filePath) {
        if (filePath == null || !filePath.endsWith(SUFFIX)) {
            return null;
        }
        int slash = Math.max(filePath.lastIndexOf('/'), filePath.lastIndexOf('\\'));
        String fileName = filePath.substring(slash + 1);
        String stem = fileName.substring(0, fileName.length() - SUFFIX.length());
        return validateStem(stem) ? filePath : null;
    }

    /** Mirror of the CLI's filename rule: empty, or letters/digits/'-'/'_'/CJK only. */
    static boolean validateStem(String stem) {
        if (stem.isEmpty()) {
            return true;
        }
        for (int i = 0; i < stem.length(); ) {
            int code = stem.codePointAt(i);
            i += Character.charCount(code);
            if (code < 0x80) {
                char ch = (char) code;
                if ((ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z')
                        || (ch >= '0' && ch <= '9') || ch == '_' || ch == '-') {
                    continue;
                }
                return false;
            }
            if (!isCjkIdeograph(code)) {
                return false;
            }
        }
        return true;
    }

    private static boolean isCjkIdeograph(int code) {
        return (code >= 0x3400 && code <= 0x4DBF)
                || (code >= 0x4E00 && code <= 0x9FFF)
                || (code >= 0xF900 && code <= 0xFAFF)
                || (code >= 0x20000 && code <= 0x2A6DF)
                || (code >= 0x2A700 && code <= 0x2B73F)
                || (code >= 0x2B740 && code <= 0x2B81F)
                || (code >= 0x2B820 && code <= 0x2CEAF)
                || (code >= 0x2CEB0 && code <= 0x2EBEF)
                || (code >= 0x2EBF0 && code <= 0x2EE5F)
                || (code >= 0x2F800 && code <= 0x2FA1F)
                || (code >= 0x30000 && code <= 0x3134F)
                || (code >= 0x31350 && code <= 0x323AF);
    }

    /** The runnable alias under the caret, or null on a group, metadata field, or empty spot. */
    static Hit findAtCaret(JsonFile file, int offset, String filePath) {
        if (offset < 0) {
            return null;
        }
        JsonProperty prop = propertyAt(file, offset);
        if (prop == null) {
            return null;
        }

        // Caret inside --cmd / --desc / --var metadata resolves to the enclosing alias;
        // metadata at the root has no enclosing alias and yields null.
        JsonProperty candidate = null;
        for (JsonProperty current = prop; current != null; current = parentProperty(current)) {
            String name = current.getName();
            if (name == null || isMetadataKey(name)) {
                continue;
            }
            if (hasMetadataAncestor(current)) {
                continue;
            }
            candidate = current;
            break;
        }
        if (candidate == null) {
            return null;
        }
        String name = candidate.getName();
        if (name == null) {
            return null;
        }
        if ("$schema".equals(name) && isRootProperty(file, candidate)) {
            return null;
        }
        JsonValue value = candidate.getValue();
        if (!isRunnable(value)) {
            return null;
        }
        List<String> words = wordsFor(candidate);
        if (words == null || words.isEmpty()) {
            return null;
        }
        return new Hit(new Address(filePath, List.copyOf(words)), value);
    }

    /** All runnable aliases in a file, flattened with nested groups. */
    static List<Item> flatten(JsonFile file, String filePath) {
        List<Item> items = new ArrayList<>();
        if (file.getTopLevelValue() instanceof JsonObject root) {
            collect(root, filePath, List.of(), true, items, preferChinese());
        }
        return items;
    }

    /** Localized description text for {@code --desc}; exposed for tests. */
    static String descriptionText(JsonValue value, boolean preferZh) {
        if (value instanceof JsonStringLiteral literal) {
            return literal.getValue();
        }
        if (!(value instanceof JsonObject desc)) {
            return "";
        }
        String zh = stringProperty(desc, "zh");
        String en = stringProperty(desc, "en");
        return preferZh ? (!zh.isEmpty() ? zh : en) : (!en.isEmpty() ? en : zh);
    }

    private static boolean preferChinese() {
        return Locale.getDefault().getLanguage().toLowerCase(Locale.ROOT).startsWith("zh");
    }

    private static String stringProperty(JsonObject object, String name) {
        JsonProperty property = object.findProperty(name);
        return property != null && property.getValue() instanceof JsonStringLiteral literal
                ? literal.getValue()
                : "";
    }

    private static void collect(JsonObject object, String filePath, List<String> prefix, boolean root,
                                List<Item> items, boolean preferZh) {
        for (JsonProperty prop : object.getPropertyList()) {
            String key = prop.getName();
            if (key == null || isMetadataKey(key) || (root && "$schema".equals(key))) {
                continue;
            }
            List<String> words = new ArrayList<>(prefix);
            words.add(key);
            JsonValue value = prop.getValue();
            Address address = new Address(filePath, List.copyOf(words));

            if (value instanceof JsonStringLiteral literal) {
                items.add(new Item(address.label(), literal.getValue(), address));
            } else if (value instanceof JsonArray array) {
                String command = commandArrayText(array);
                if (command != null && !command.isEmpty()) {
                    items.add(new Item(address.label(), command, address));
                }
            } else if (value instanceof JsonObject child) {
                JsonProperty cmdProperty = child.findProperty("--cmd");
                if (cmdProperty != null) {
                    String command = commandValueText(cmdProperty.getValue());
                    JsonProperty descProperty = child.findProperty("--desc");
                    String desc = descProperty == null ? "" : descriptionText(descProperty.getValue(), preferZh);
                    List<String> parts = new ArrayList<>();
                    if (!desc.isEmpty()) {
                        parts.add(desc);
                    } else if (command != null && !command.isEmpty()) {
                        parts.add(command);
                    }
                    String cwd = stringProperty(child, "--cwd");
                    if (!cwd.isEmpty()) {
                        parts.add("cwd:" + cwd);
                    }
                    String mode = readMode(child.findProperty("--mode"));
                    if (!"normal".equals(mode)) {
                        parts.add(mode);
                    }
                    items.add(new Item(address.label(), String.join("  ", parts), address));
                } else {
                    collect(child, filePath, words, false, items, preferZh);
                }
            }
        }
    }

    private static JsonProperty propertyAt(JsonFile file, int offset) {
        int length = file.getTextLength();
        if (length == 0) {
            return null;
        }
        int clamped = Math.min(offset, length - 1);
        PsiElement leaf = file.findElementAt(clamped);
        if (leaf == null && offset > 0) {
            leaf = file.findElementAt(offset - 1);
        }
        if (leaf != null) {
            JsonProperty prop = PsiTreeUtil.getParentOfType(leaf, JsonProperty.class, false);
            if (prop != null) {
                return prop;
            }
        }
        return propertyOnLineBefore(file, offset);
    }

    private static JsonProperty propertyOnLineBefore(JsonFile file, int offset) {
        String text = file.getText();
        int clamped = Math.min(offset, text.length());
        int line = StringUtil.offsetToLineNumber(text, clamped);
        JsonProperty best = null;
        int bestStart = -1;
        for (JsonProperty prop : PsiTreeUtil.findChildrenOfType(file, JsonProperty.class)) {
            int start = prop.getTextRange().getStartOffset();
            if (start > clamped) {
                continue;
            }
            if (StringUtil.offsetToLineNumber(text, start) != line) {
                continue;
            }
            if (start > bestStart) {
                bestStart = start;
                best = prop;
            }
        }
        return best;
    }

    private static JsonProperty parentProperty(JsonProperty prop) {
        PsiElement object = prop.getParent();
        if (object == null) {
            return null;
        }
        PsiElement parent = object.getParent();
        return parent instanceof JsonProperty property ? property : null;
    }

    private static boolean hasMetadataAncestor(JsonProperty prop) {
        for (JsonProperty current = parentProperty(prop); current != null; current = parentProperty(current)) {
            String name = current.getName();
            if (isMetadataKey(name)) {
                return true;
            }
        }
        return false;
    }

    private static boolean isRootProperty(JsonFile file, JsonProperty prop) {
        return prop.getParent() instanceof JsonObject object && object.equals(file.getTopLevelValue());
    }

    private static List<String> wordsFor(JsonProperty prop) {
        List<String> words = new ArrayList<>();
        for (PsiElement current = prop; current != null; ) {
            if (!(current instanceof JsonProperty property)) {
                return words.isEmpty() ? null : words;
            }
            String name = property.getName();
            if (name == null || isMetadataKey(name)) {
                return null;
            }
            words.add(0, name);
            PsiElement object = property.getParent();
            current = object == null ? null : object.getParent();
        }
        return words;
    }

    static boolean isRunnable(JsonValue value) {
        if (value instanceof JsonStringLiteral) {
            return true;
        }
        if (value instanceof JsonArray array) {
            return commandArrayText(array) != null;
        }
        if (value instanceof JsonObject object) {
            return object.findProperty("--cmd") != null;
        }
        return false;
    }

    static RawCommand rawCommand(JsonValue value) {
        if (value instanceof JsonStringLiteral literal) {
            String command = literal.getValue();
            return command.trim().isEmpty() ? null : new RawCommand(command, null, null, "normal");
        }
        if (value instanceof JsonArray array) {
            if (sequenceArrayPaths(array) != null) {
                return null;
            }
            List<String> argv = execArrayArgv(array);
            if (argv != null) {
                return new RawCommand(null, List.copyOf(argv), null, "normal");
            }
            String command = commandArrayText(array);
            return command != null && !command.trim().isEmpty()
                    ? new RawCommand(command, null, null, "normal")
                    : null;
        }
        if (value instanceof JsonObject object) {
            JsonProperty cmdProperty = object.findProperty("--cmd");
            if (cmdProperty == null) {
                return null;
            }
            String cwd = stringProperty(object, "--cwd");
            String mode = readMode(object.findProperty("--mode"));
            JsonValue cmdValue = cmdProperty.getValue();
            if (cmdValue instanceof JsonArray cmdArray && sequenceArrayPaths(cmdArray) != null) {
                return null;
            }
            List<String> argv = cmdValue instanceof JsonArray array ? execArrayArgv(array) : null;
            if (argv != null) {
                return new RawCommand(null, List.copyOf(argv), cwd.isEmpty() ? null : cwd, mode);
            }
            String command = commandValueText(cmdValue);
            if (command == null) {
                return null;
            }
            return new RawCommand(command, null, cwd.isEmpty() ? null : cwd, mode);
        }
        return null;
    }

    private static String commandArrayText(JsonArray array) {
        List<String> sequence = sequenceArrayPaths(array);
        if (sequence != null) {
            return "-> " + String.join(", ", sequence);
        }
        List<String> argv = execArrayArgv(array);
        if (argv != null) {
            return String.join(" ", argv);
        }
        List<JsonValue> values = array.getValueList();
        if (values.isEmpty()) {
            return null;
        }
        JsonValue first = values.get(0);
        boolean tagged = first instanceof JsonNumberLiteral number && "0".equals(number.getText());
        List<JsonValue> items = tagged ? values.subList(1, values.size()) : values;
        if (items.isEmpty()) {
            return null;
        }
        List<String> parts = new ArrayList<>(items.size());
        for (JsonValue value : items) {
            if (!(value instanceof JsonStringLiteral literal)) {
                return null;
            }
            parts.add(literal.getValue());
        }
        return String.join(" ", parts);
    }

    /** Sequence paths of `[2, "dev.lint", ...]` or `[3, "lint", ...]`; null when not that shape. */
    private static List<String> sequenceArrayPaths(JsonArray array) {
        List<JsonValue> values = array.getValueList();
        if (values.size() < 2) {
            return null;
        }
        JsonValue tag = values.get(0);
        if (!(tag instanceof JsonNumberLiteral number)
                || !("2".equals(number.getText()) || "3".equals(number.getText()))) {
            return null;
        }
        List<String> paths = new ArrayList<>(values.size() - 1);
        for (int i = 1; i < values.size(); i++) {
            if (!(values.get(i) instanceof JsonStringLiteral literal) || literal.getValue().isEmpty()) {
                return null;
            }
            paths.add(literal.getValue());
        }
        return paths;
    }

    /** Sequence target paths of a bare array or `--cmd` object; null when not a sequence alias. */
    static List<String> sequencePaths(JsonValue value) {
        if (value instanceof JsonArray array) {
            return sequenceArrayPaths(array);
        }
        if (value instanceof JsonObject object) {
            JsonProperty cmd = object.findProperty("--cmd");
            if (cmd != null && cmd.getValue() instanceof JsonArray array) {
                return sequenceArrayPaths(array);
            }
        }
        return null;
    }

    /** Direct-exec argv of `[1, program, args...]`; null when not that shape. */
    private static List<String> execArrayArgv(JsonArray array) {
        List<JsonValue> values = array.getValueList();
        if (values.size() < 2) {
            return null;
        }
        JsonValue tag = values.get(0);
        if (!(tag instanceof JsonNumberLiteral number) || !"1".equals(number.getText())) {
            return null;
        }
        List<String> argv = new ArrayList<>(values.size() - 1);
        for (int i = 1; i < values.size(); i++) {
            if (!(values.get(i) instanceof JsonStringLiteral literal)) {
                return null;
            }
            argv.add(literal.getValue());
        }
        return argv.get(0).isEmpty() ? null : argv;
    }

    private static String commandValueText(JsonValue value) {
        if (value instanceof JsonStringLiteral literal) {
            String command = literal.getValue();
            return command.trim().isEmpty() ? null : command;
        }
        if (value instanceof JsonArray array) {
            String command = commandArrayText(array);
            return command != null && !command.trim().isEmpty() ? command : null;
        }
        return null;
    }

    static String readMode(JsonProperty property) {
        if (property == null || !(property.getValue() instanceof JsonStringLiteral literal)) {
            return "normal";
        }
        String value = literal.getValue();
        return "interactive".equals(value) || "silent".equals(value) ? value : "normal";
    }
}
