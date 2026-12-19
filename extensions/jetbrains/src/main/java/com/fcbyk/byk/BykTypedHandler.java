package com.fcbyk.byk;

import com.intellij.codeInsight.AutoPopupController;
import com.intellij.codeInsight.editorActions.TypedHandlerDelegate;
import com.intellij.codeInsight.lookup.LookupManager;
import com.intellij.openapi.editor.Document;
import com.intellij.openapi.editor.Editor;
import com.intellij.openapi.project.Project;
import com.intellij.psi.PsiFile;
import org.jetbrains.annotations.NotNull;

/**
 * The platform auto-popup only fires on letters, digits and {@code _}. Trigger it for the
 * byk-specific characters so {@code --} keys and {@code ${...}} variables complete as typed.
 */
public class BykTypedHandler extends TypedHandlerDelegate {

    @Override
    public @NotNull Result charTyped(char c, @NotNull Project project, @NotNull Editor editor, @NotNull PsiFile file) {
        if (!BykVars.isAliasOrTapFile(file.getName())) {
            return Result.CONTINUE;
        }
        if (LookupManager.getActiveLookup(editor) != null) {
            return Result.CONTINUE;
        }

        Document document = editor.getDocument();
        int offset = editor.getCaretModel().getOffset();
        if (shouldTrigger(c, document, offset)) {
            AutoPopupController.getInstance(project).scheduleAutoPopup(editor);
        }
        return Result.CONTINUE;
    }

    static boolean shouldTrigger(char c, Document document, int offset) {
        if (c == '$') {
            return isInsideString(document, offset) && !isEscaped(document.getCharsSequence(), offset - 1);
        }
        if (c == '{') {
            return offset >= 2
                    && document.getCharsSequence().charAt(offset - 2) == '$'
                    && isInsideString(document, offset);
        }
        if (c == '-') {
            return isDashesPropertyKey(document, offset);
        }
        return false;
    }

    private static boolean isInsideString(Document document, int offset) {
        int lineStart = document.getLineStartOffset(document.getLineNumber(offset));
        return isInsideString(document.getCharsSequence(), lineStart, offset);
    }

    private static boolean isInsideString(CharSequence text, int from, int to) {
        boolean inString = false;
        for (int i = from; i < to; i++) {
            char ch = text.charAt(i);
            if (inString && ch == '\\') {
                i++;
                continue;
            }
            if (ch == '"') {
                inString = !inString;
            }
        }
        return inString;
    }

    private static boolean isEscaped(CharSequence text, int index) {
        int backslashes = 0;
        for (int i = index - 1; i >= 0 && text.charAt(i) == '\\'; i--) {
            backslashes++;
        }
        return backslashes % 2 == 1;
    }

    /**
     * True when the caret sits at the start of an object key that so far contains only {@code -},
     * which is where {@code --cmd}-style metadata keys begin.
     */
    private static boolean isDashesPropertyKey(Document document, int offset) {
        CharSequence text = document.getCharsSequence();
        int lineStart = document.getLineStartOffset(document.getLineNumber(offset));

        boolean inString = false;
        int openQuote = -1;
        for (int i = lineStart; i < offset; i++) {
            char ch = text.charAt(i);
            if (inString && ch == '\\') {
                i++;
                continue;
            }
            if (ch == '"') {
                if (!inString) {
                    openQuote = i;
                }
                inString = !inString;
            }
        }
        if (!inString || openQuote < 0 || offset == openQuote + 1) {
            return false;
        }
        for (int i = openQuote + 1; i < offset; i++) {
            if (text.charAt(i) != '-') {
                return false;
            }
        }

        int previous = openQuote - 1;
        while (previous >= 0 && Character.isWhitespace(text.charAt(previous))) {
            previous--;
        }
        if (previous < 0) {
            return false;
        }
        char prevChar = text.charAt(previous);
        return prevChar == '{' || prevChar == ',';
    }
}
