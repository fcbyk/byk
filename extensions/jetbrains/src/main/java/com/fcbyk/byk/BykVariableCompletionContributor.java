package com.fcbyk.byk;

import com.intellij.codeInsight.completion.CompletionContributor;
import com.intellij.codeInsight.completion.CompletionParameters;
import com.intellij.codeInsight.completion.CompletionResultSet;
import com.intellij.codeInsight.completion.InsertHandler;
import com.intellij.codeInsight.completion.InsertionContext;
import com.intellij.codeInsight.completion.PlainPrefixMatcher;
import com.intellij.codeInsight.completion.PrioritizedLookupElement;
import com.intellij.codeInsight.lookup.LookupElement;
import com.intellij.codeInsight.lookup.LookupElementBuilder;
import com.intellij.json.psi.JsonStringLiteral;
import com.intellij.openapi.editor.Document;
import com.intellij.openapi.util.TextRange;
import com.intellij.psi.PsiElement;
import com.intellij.psi.util.PsiTreeUtil;
import org.jetbrains.annotations.NotNull;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * Completes {@code ${...}} variable names inside byk alias and tap strings. JSON Schema can
 * only suggest whole string values from {@code enum}/{@code default}, so this needs its own
 * contributor.
 */
public class BykVariableCompletionContributor extends CompletionContributor {

    private static final Pattern VARIABLE_PREFIX = Pattern.compile("\\$(\\{?)([A-Za-z0-9_.]*)$");

    private static final InsertHandler<LookupElement> VARIABLE_INSERT_HANDLER = BykVariableCompletionContributor::insertVariable;

    @Override
    public void fillCompletionVariants(@NotNull CompletionParameters parameters, @NotNull CompletionResultSet result) {
        if (!BykVars.isAliasOrTapFile(parameters.getOriginalFile().getName())) {
            return;
        }

        PsiElement position = parameters.getPosition();
        JsonStringLiteral literal = PsiTreeUtil.getParentOfType(position, JsonStringLiteral.class, false);
        if (literal != null && literal.isPropertyName()) {
            return;
        }

        Document document = parameters.getEditor().getDocument();
        int offset = parameters.getOffset();
        int lineStart = document.getLineStartOffset(document.getLineNumber(offset));
        String before = document.getText(new TextRange(lineStart, offset));
        if (!isInsideString(before)) {
            return;
        }

        Matcher matcher = VARIABLE_PREFIX.matcher(before);
        if (!matcher.find() || isEscaped(before, matcher.start())) {
            return;
        }

        String partial = matcher.group(2);
        String lowerPartial = partial.toLowerCase(Locale.ROOT);
        Set<String> declared = BykVars.declaredVariables(parameters.getOriginalFile());

        List<BykVars.Candidate> candidates = new ArrayList<>();
        for (String name : declared) {
            if (name.toLowerCase(Locale.ROOT).startsWith(lowerPartial)) {
                String category = BykVars.BUILTIN_NAMES.contains(name) ? "自定义变量（覆盖内置）" : "自定义变量";
                candidates.add(new BykVars.Candidate(name, "由 --var 声明", category, 2.0));
            }
        }
        for (BykVars.Variable variable : BykVars.BUILTINS) {
            if (declared.contains(variable.name())) {
                continue;
            }
            if (variable.name().toLowerCase(Locale.ROOT).startsWith(lowerPartial)) {
                candidates.add(new BykVars.Candidate(variable.name(), variable.description(), "内置变量", 1.0));
            }
        }
        for (BykVars.Variable variable : BykVars.PLACEHOLDERS) {
            if (variable.name().toLowerCase(Locale.ROOT).startsWith(lowerPartial)) {
                candidates.add(new BykVars.Candidate(variable.name(), variable.description(), "别名占位符", 0.0));
            }
        }
        if (candidates.isEmpty()) {
            return;
        }

        CompletionResultSet prefixed = result.withPrefixMatcher(new PlainPrefixMatcher(partial, true));
        for (BykVars.Candidate candidate : candidates) {
            LookupElement element = LookupElementBuilder.create(candidate.name())
                    .withPresentableText("${" + candidate.name() + "}")
                    .withTailText(" " + candidate.description(), true)
                    .withTypeText(candidate.category(), true)
                    .withInsertHandler(VARIABLE_INSERT_HANDLER);
            if (candidate.priority() > 0) {
                element = PrioritizedLookupElement.withPriority(element, candidate.priority());
            }
            prefixed.addElement(element);
        }
        result.stopHere();
    }

    private static boolean isInsideString(CharSequence linePrefix) {
        boolean inString = false;
        for (int i = 0; i < linePrefix.length(); i++) {
            char ch = linePrefix.charAt(i);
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
     * The platform only replaces the alphanumeric prefix, which stops at {@code _} and {@code .}
     * in variable names, so rewrite the whole {@code $...} expression here.
     */
    private static void insertVariable(InsertionContext context, LookupElement item) {
        Document document = context.getDocument();
        CharSequence text = document.getCharsSequence();
        int start = context.getStartOffset();
        int tail = context.getTailOffset();

        int dollar = start;
        while (dollar > 0) {
            char ch = text.charAt(dollar - 1);
            if (ch == '$') {
                dollar--;
                break;
            }
            if (isVariableTextChar(ch) || ch == '{') {
                dollar--;
                continue;
            }
            break;
        }
        if (dollar >= text.length() || text.charAt(dollar) != '$') {
            return;
        }

        boolean braceTyped = dollar + 1 < text.length() && text.charAt(dollar + 1) == '{';
        boolean hasClosingBrace = braceTyped && tail < text.length() && text.charAt(tail) == '}';
        String replacement = "${" + item.getLookupString() + "}";
        int replaceEnd = hasClosingBrace ? tail + 1 : tail;
        document.replaceString(dollar, replaceEnd, replacement);
        context.getEditor().getCaretModel().moveToOffset(dollar + replacement.length());
    }

    private static boolean isVariableTextChar(char ch) {
        return (ch >= 'a' && ch <= 'z') || (ch >= 'A' && ch <= 'Z')
                || (ch >= '0' && ch <= '9') || ch == '_' || ch == '.';
    }
}
