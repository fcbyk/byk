package com.fcbyk.byk;

import com.intellij.json.psi.JsonFile;
import com.intellij.json.psi.JsonObject;
import com.intellij.json.psi.JsonProperty;
import com.intellij.json.psi.JsonStringLiteral;
import com.intellij.json.psi.JsonValue;
import com.intellij.testFramework.fixtures.BasePlatformTestCase;

import java.nio.file.Path;
import java.util.List;

public class BykAliasTest extends BasePlatformTestCase {

    private BykAliases.Hit hitAtCaret() {
        JsonFile file = (JsonFile) myFixture.getFile();
        int offset = myFixture.getEditor().getCaretModel().getOffset();
        return BykAliases.findAtCaret(file, offset, "work@test");
    }

    private JsonValue valueOf(String property) {
        JsonFile file = (JsonFile) myFixture.getFile();
        JsonObject root = (JsonObject) file.getTopLevelValue();
        JsonProperty prop = root.findProperty(property);
        assertNotNull(prop);
        return prop.getValue();
    }

    public void testStringAliasUnderCaret() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"build\": \"go <caret>build\"\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals("work@test", hit.address().scope());
        assertEquals(List.of("build"), hit.address().words());
        assertEquals("work@test build", hit.address().label());
        assertTrue(hit.value() instanceof JsonStringLiteral);
    }

    public void testKeyNameUnderCaret() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"bu<caret>ild\": \"go build\"\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("build"), hit.address().words());
    }

    public void testObjectCmdFieldResolvesToAlias() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"deploy\": {\n    \"--cmd\": \"deploy <caret>--env\"\n  }\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("deploy"), hit.address().words());
    }

    public void testLocalizedDescFieldResolvesToAlias() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"deploy\": {\n    \"--cmd\": \"deploy\",\n    \"--desc\": { \"zh\": \"部<caret>署\", \"en\": \"deploy\" }\n  }\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("deploy"), hit.address().words());
    }

    public void testNestedGroupAlias() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"danger\": {\n    \"drop\": \"rm -rf <caret>{path}\"\n  }\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("danger", "drop"), hit.address().words());
        assertEquals("work@test danger drop", hit.address().label());
    }

    public void testGroupLineIsNotRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"danger\": {<caret>\n    \"drop\": \"rm -rf {path}\"\n  }\n}");
        assertNull(hitAtCaret());
    }

    public void testRootMetadataIsNotRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--cwd\": \"${file_<caret>dir}\"\n}");
        assertNull(hitAtCaret());
    }

    public void testVarValueIsNotRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--var\": { \"CUSTOM\": \"/tmp/<caret>c\" }\n}");
        assertNull(hitAtCaret());
    }

    public void testSchemaIsNotRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"$schema\": \"./byk-<caret>schema.json\"\n}");
        assertNull(hitAtCaret());
    }

    public void testArrayAliasRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"multi\": [\"echo\", \"<caret>hi\"]\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("multi"), hit.address().words());
    }

    public void testExecArrayAliasRunnable() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"run\": [1, \"cargo\", \"<caret>run\"]\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("run"), hit.address().words());
    }

    public void testFlattenExecArrayAlias() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"run\": [1, \"cargo\", \"run\"]\n}");
        List<BykAliases.Item> items = BykAliases.flatten((JsonFile) myFixture.getFile(), "work@test");
        assertEquals(1, items.size());
        assertEquals("work@test run", items.get(0).label());
        assertEquals("cargo run", items.get(0).description());
    }

    public void testFlattenAliases() {
        myFixture.configureByText("test.byk.json",
                "{\n"
                        + "  \"$schema\": \"./x.json\",\n"
                        + "  \"--cwd\": \"${file_dir}\",\n"
                        + "  \"build\": \"go build\",\n"
                        + "  \"multi\": [\"echo\", \"hi\"],\n"
                        + "  \"deploy\": {\n"
                        + "    \"--cmd\": \"deploy --env {env}\",\n"
                        + "    \"--desc\": \"部署\",\n"
                        + "    \"--cwd\": \"./app\",\n"
                        + "    \"--mode\": \"interactive\"\n"
                        + "  },\n"
                        + "  \"danger\": {\n"
                        + "    \"--mode\": \"interactive\",\n"
                        + "    \"drop\": \"rm -rf {path}\",\n"
                        + "    \"backup\": { \"--cmd\": \"rsync -a ./ {dest}\", \"--mode\": \"silent\" }\n"
                        + "  }\n"
                        + "}");
        List<BykAliases.Item> items = BykAliases.flatten((JsonFile) myFixture.getFile(), "work@test");
        assertEquals(5, items.size());
        assertEquals("work@test build", items.get(0).label());
        assertEquals("go build", items.get(0).description());
        assertEquals("work@test multi", items.get(1).label());
        assertEquals("echo hi", items.get(1).description());
        assertEquals("work@test deploy", items.get(2).label());
        assertEquals("部署  cwd:./app  interactive", items.get(2).description());
        assertEquals("work@test danger drop", items.get(3).label());
        assertEquals("rm -rf {path}", items.get(3).description());
        assertEquals("work@test danger backup", items.get(4).label());
        assertEquals("rsync -a ./ {dest}  silent", items.get(4).description());
    }

    public void testLocalizedDescriptionText() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"--desc\": { \"zh\": \"部署\", \"en\": \"deploy\" }\n}");
        JsonValue value = valueOf("--desc");
        assertEquals("部署", BykAliases.descriptionText(value, true));
        assertEquals("deploy", BykAliases.descriptionText(value, false));
    }

    public void testDashPrefixedAliasUnderCaret() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"-deploy\": \"echo <caret>hi\"\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("-deploy"), hit.address().words());
    }

    public void testNestedDashPrefixedAlias() {
        myFixture.configureByText("test.byk.json",
                "{\n  \"group\": {\n    \"-x\": \"echo <caret>hi\"\n  }\n}");
        BykAliases.Hit hit = hitAtCaret();
        assertNotNull(hit);
        assertEquals(List.of("group", "-x"), hit.address().words());
    }

    public void testFlattenIncludesDashPrefixedAliases() {
        myFixture.configureByText("test.byk.json",
                "{\n"
                        + "  \"--cwd\": \"${file_dir}\",\n"
                        + "  \"-deploy\": \"echo hi\",\n"
                        + "  \"group\": {\n"
                        + "    \"--mode\": \"silent\",\n"
                        + "    \"-x\": \"echo nested\"\n"
                        + "  }\n"
                        + "}");
        List<BykAliases.Item> items = BykAliases.flatten((JsonFile) myFixture.getFile(), "work@test");
        assertEquals(2, items.size());
        assertEquals("work@test -deploy", items.get(0).label());
        assertEquals("echo hi", items.get(0).description());
        assertEquals("work@test group -x", items.get(1).label());
        assertEquals("echo nested", items.get(1).description());
    }

    public void testFileKey() {
        assertEquals("work@run", BykAliases.fileKey("run.byk.json"));
        assertEquals("work@", BykAliases.fileKey(".byk.json"));
        assertEquals("work@工具", BykAliases.fileKey("工具.byk.json"));
        assertNull(BykAliases.fileKey("aaa.bbb.byk.json"));
        assertNull(BykAliases.fileKey("byk.tap.json"));
        assertNull(BykAliases.fileKey("run.json"));
    }

    public void testRawCommand() {
        myFixture.configureByText("test.byk.json",
                "{\n"
                        + "  \"str\": \"echo hi\",\n"
                        + "  \"arr\": [\"echo\", \"hi\"],\n"
                        + "  \"tagged\": [0, \"echo\", \"tagged\"],\n"
                        + "  \"seq\": [2, \"dev.lint\", \"dev.test\"],\n"
                        + "  \"seqRel\": [3, \"lint\", \"test\"],\n"
                        + "  \"obj\": { \"--cmd\": \"echo hi\", \"--cwd\": \"sub\", \"--mode\": \"interactive\" },\n"
                        + "  \"exec\": [1, \"cargo\", \"run\"],\n"
                        + "  \"execObj\": { \"--cmd\": [1, \"npm.cmd\", \"run\", \"dev\"], \"--cwd\": \"web\", \"--mode\": \"silent\" },\n"
                        + "  \"group\": { \"child\": \"echo\" }\n"
                        + "}");
        BykAliases.RawCommand str = BykAliases.rawCommand(valueOf("str"));
        assertNotNull(str);
        assertEquals("echo hi", str.command());
        assertNull(str.argv());
        assertNull(str.cwd());
        assertEquals("normal", str.mode());

        BykAliases.RawCommand arr = BykAliases.rawCommand(valueOf("arr"));
        assertNotNull(arr);
        assertEquals("echo hi", arr.command());
        assertNull(arr.argv());

        BykAliases.RawCommand tagged = BykAliases.rawCommand(valueOf("tagged"));
        assertNotNull(tagged);
        assertEquals("echo tagged", tagged.command());
        assertNull(tagged.argv());

        assertNull(BykAliases.rawCommand(valueOf("seq")));
        assertEquals(List.of("dev.lint", "dev.test"), BykAliases.sequencePaths(valueOf("seq")));
        assertNull(BykAliases.rawCommand(valueOf("seqRel")));
        assertEquals(List.of("lint", "test"), BykAliases.sequencePaths(valueOf("seqRel")));

        BykAliases.RawCommand obj = BykAliases.rawCommand(valueOf("obj"));
        assertNotNull(obj);
        assertEquals("echo hi", obj.command());
        assertNull(obj.argv());
        assertEquals("sub", obj.cwd());
        assertEquals("interactive", obj.mode());

        BykAliases.RawCommand exec = BykAliases.rawCommand(valueOf("exec"));
        assertNotNull(exec);
        assertNull(exec.command());
        assertEquals(List.of("cargo", "run"), exec.argv());
        assertEquals("normal", exec.mode());

        BykAliases.RawCommand execObj = BykAliases.rawCommand(valueOf("execObj"));
        assertNotNull(execObj);
        assertNull(execObj.command());
        assertEquals(List.of("npm.cmd", "run", "dev"), execObj.argv());
        assertEquals("web", execObj.cwd());
        assertEquals("silent", execObj.mode());

        assertNull(BykAliases.rawCommand(valueOf("group")));
    }

    public void testResolveParsing() {
        BykResolve.Result result = BykResolve.parse("{\n"
                + "  \"key\": \"deploy\",\n"
                + "  \"source\": \"work@run\",\n"
                + "  \"sourcePath\": \"/proj/run.byk.json\",\n"
                + "  \"command\": \"deploy --env staging\",\n"
                + "  \"cwd\": \"/proj\",\n"
                + "  \"paths\": [\"/proj/scripts\"],\n"
                + "  \"mode\": \"normal\",\n"
                + "  \"interactive\": false,\n"
                + "  \"description\": null\n"
                + "}");
        assertNotNull(result);
        assertEquals("deploy --env staging", result.command());
        assertNull(result.argv());
        assertEquals("/proj", result.cwd());
        assertEquals(List.of("/proj/scripts"), result.paths());
        assertEquals("normal", result.mode());
        assertFalse(result.interactive());

        BykResolve.Result exec = BykResolve.parse("{\n"
                + "  \"key\": \"run\",\n"
                + "  \"source\": \"work@run\",\n"
                + "  \"command\": \"cargo run --release\",\n"
                + "  \"argv\": [\"cargo\", \"run\", \"--release\"],\n"
                + "  \"cwd\": \"/proj\",\n"
                + "  \"paths\": [],\n"
                + "  \"mode\": \"normal\",\n"
                + "  \"interactive\": false\n"
                + "}");
        assertNotNull(exec);
        assertEquals(List.of("cargo", "run", "--release"), exec.argv());
        assertEquals("cargo run --release", exec.command());

        BykResolve.Result legacy = BykResolve.parse("{\n"
                + "  \"command\": \"x\",\n"
                + "  \"cwd\": \"/p\",\n"
                + "  \"interactive\": true\n"
                + "}");
        assertNotNull(legacy);
        assertEquals("interactive", legacy.mode());
        assertTrue(legacy.interactive());
        assertEquals(List.of(), legacy.paths());

        BykResolve.Result sequence = BykResolve.parse("{\n"
                + "  \"key\": \"dev.all\",\n"
                + "  \"source\": \"work@run\",\n"
                + "  \"sequence\": [\"dev.lint\", \"dev.test\"],\n"
                + "  \"cwd\": \"/proj\",\n"
                + "  \"paths\": [],\n"
                + "  \"mode\": \"normal\",\n"
                + "  \"interactive\": false\n"
                + "}");
        assertNotNull(sequence);
        assertNull(sequence.command());
        assertEquals(List.of("dev.lint", "dev.test"), sequence.sequence());
    }

    public void testShellQuoting() {
        assertEquals("'a b'", BykShell.quote("a b", "/bin/zsh"));
        assertEquals("'it'\\''s'", BykShell.quote("it's", "/bin/zsh"));
        assertEquals("'it''s'", BykShell.quote("it's", "powershell.exe"));
        assertEquals("'it''s'", BykShell.quote("it's", "C:\\Program Files\\PowerShell\\7\\pwsh.exe"));
        assertEquals("\"a b\"", BykShell.quote("a b", "C:\\Windows\\System32\\cmd.exe"));
        assertEquals("'/opt/byk' alias.run 'work@run' 'dev' 'build'",
                BykShell.command("/bin/zsh", "/opt/byk", "work@run", List.of("dev", "build")));
    }

    public void testResolveCwd() {
        assertEquals(Path.of("/tmp/proj/sub"),
                BykRunner.resolveCwd("sub", Path.of("/tmp/proj")));
        assertEquals(Path.of("/tmp/abs"),
                BykRunner.resolveCwd("/tmp/abs", Path.of("/tmp/proj")));
    }
}
