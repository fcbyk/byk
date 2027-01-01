package com.fcbyk.byk;

import com.intellij.codeInsight.lookup.Lookup;
import com.intellij.codeInsight.lookup.LookupElement;
import com.intellij.openapi.editor.Document;
import com.intellij.testFramework.fixtures.BasePlatformTestCase;

import java.util.List;

public class BykCompletionTest extends BasePlatformTestCase {

    public void testBuiltinVariableCompletionAfterDollar() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cwd\": \"$<caret>\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        assertNotNull(elements);
        List<String> strings = myFixture.getLookupElementStrings();
        assertNotNull(strings);
        assertContainsElements(strings, "FCBYK_HOME", "work_dir", "file_dir", "deps_dir", "init_deps", "args", "...args");
    }

    public void testDeclaredVariableShadowsBuiltin() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--var\": { \"work_dir\": \"/tmp/w\", \"CUSTOM\": \"/tmp/c\" },\n  \"--cwd\": \"${<caret>\"\n}");
        myFixture.completeBasic();
        List<String> strings = myFixture.getLookupElementStrings();
        assertNotNull(strings);
        assertEquals(1, strings.stream().filter("work_dir"::equals).count());
        assertContainsElements(strings, "CUSTOM", "work_dir");
    }

    public void testPartialAfterUnderscoreReplacesWholeVariable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cwd\": \"${work_d<caret>\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"--cwd\": \"${work_dir}\"\n}");
    }

    public void testClosingBraceIsNotDuplicated() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cwd\": \"${work_<caret>}\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"--cwd\": \"${work_dir}\"\n}");
    }

    public void testDollarWithoutBraceAddsBraces() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cwd\": \"$FCB<caret>\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"--cwd\": \"${FCBYK_HOME}\"\n}");
    }

    public void testDotsPartialReplacesWholePlaceholder() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cmd\": \"echo $...ar<caret>\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"--cmd\": \"echo ${...args}\"\n}");
    }

    public void testCustomVariableCompletion() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--var\": { \"CUSTOM\": \"/tmp/c\" },\n  \"--cwd\": \"${CUS<caret>\"\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"--var\": { \"CUSTOM\": \"/tmp/c\" },\n  \"--cwd\": \"${CUSTOM}\"\n}");
    }

    public void testEscapedDollarDoesNotComplete() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cmd\": \"\\${work_<caret>\"\n}");
        myFixture.completeBasic();
        List<String> strings = myFixture.getLookupElementStrings();
        assertTrue(strings == null || strings.isEmpty());
    }

    public void testPropertyKeyDoesNotOfferVariables() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"$<caret>\"\n}");
        myFixture.completeBasic();
        List<String> strings = myFixture.getLookupElementStrings();
        if (strings != null) {
            assertFalse(strings.contains("FCBYK_HOME"));
            assertFalse(strings.contains("work_dir"));
        }
    }

    public void testTapFileOffersVariables() {
        myFixture.configureByText("byk.tap.json",
                "{\n  \"demo\": {\n    \"--cwd\": \"${work_<caret>\"\n  }\n}");
        LookupElement[] elements = myFixture.completeBasic();
        if (elements != null) {
            myFixture.finishLookup(Lookup.NORMAL_SELECT_CHAR);
        }
        myFixture.checkResult("{\n  \"demo\": {\n    \"--cwd\": \"${work_dir}\"\n  }\n}");
    }

    public void testTypedHandlerTriggersOnDashInPropertyKey() {
        myFixture.configureByText("test.byk.json", "{\n  \"-<caret>\"\n}");
        assertTrue(BykTypedHandler.shouldTrigger('-', document(), offset()));
    }

    public void testTypedHandlerIgnoresDashInValue() {
        myFixture.configureByText("test.byk.json", "{\n  \"--cmd\": \"-<caret>\"\n}");
        assertFalse(BykTypedHandler.shouldTrigger('-', document(), offset()));
    }

    public void testTypedHandlerTriggersOnDollarAndBrace() {
        myFixture.configureByText("test.byk.json", "{\n  \"--cwd\": \"$<caret>\"\n}");
        assertTrue(BykTypedHandler.shouldTrigger('$', document(), offset()));

        myFixture.configureByText("test.byk.json", "{\n  \"--cwd\": \"${<caret>\"\n}");
        assertTrue(BykTypedHandler.shouldTrigger('{', document(), offset()));
    }

    public void testTypedHandlerIgnoresEscapedDollar() {
        myFixture.configureByText("test.byk.json", "{\n  \"--cwd\": \"\\$<caret>\"\n}");
        assertFalse(BykTypedHandler.shouldTrigger('$', document(), offset()));
    }

    private Document document() {
        return myFixture.getEditor().getDocument();
    }

    private int offset() {
        return myFixture.getEditor().getCaretModel().getOffset();
    }
}
