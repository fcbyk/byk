package com.fcbyk.byk;

import com.intellij.json.psi.JsonFile;
import com.intellij.json.psi.JsonObject;
import com.intellij.json.psi.JsonProperty;
import com.intellij.json.psi.JsonValue;
import com.intellij.psi.PsiFile;

import java.util.LinkedHashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Pattern;

final class BykVars {

    record Variable(String name, String description) {}

    record Candidate(String name, String description, String category, double priority) {}

    private static final Pattern VARIABLE_NAME = Pattern.compile("[A-Za-z_][A-Za-z0-9_]*");

    // Mirror extensions/vscode/src/extension.ts (BUILTIN_VARIABLES / ARGUMENT_PLACEHOLDERS).
    static final List<Variable> BUILTINS = List.of(
            new Variable("FCBYK_HOME", "~/.fcbyk：byk 的资源根目录"),
            new Variable("work_dir", "调用 byk 时的目录，不受 --cwd 影响"),
            new Variable("file_dir", "当前别名文件所在目录"),
            new Variable("file_stem", "当前别名文件自身的主名（tool.byk.json → tool，匿名文件用 @）"),
            new Variable("deps_dir", "当前别名文件的专属依赖目录（<文件目录>/.byk_deps/<文件名>，匿名文件用 @）"),
            new Variable("deps_pip_bin", "专属目录里 venv 的 bin（Windows 是 Scripts），可直接放进 --paths"),
            new Variable("deps_npm_bin", "专属目录里的 node_modules/.bin，可直接放进 --paths"),
            new Variable("cwd_node_bin", "别名工作目录下的 node_modules/.bin；只在 --paths 中按 --cwd 解析"),
            new Variable("python", "跨平台 Python 命令名：Unix 是 python3，Windows 是 python"),
            new Variable("py_venv_init", "在 ${deps_dir}/.venv 建 venv 的成品命令，写进 --cmd"),
            new Variable("init_deps", "建专属目录并写 .gitignore 的成品命令，幂等，写进 --cmd")
    );

    static final List<Variable> PLACEHOLDERS = List.of(
            new Variable("args", "所有原始参数；不消耗参数位置"),
            new Variable("...args", "剩余参数：去掉已被其他占位符消耗的位置；不消耗参数位置")
    );

    static final Set<String> BUILTIN_NAMES = names(BUILTINS);

    private static final Set<String> RESERVED_NAMES = Set.of("args");

    private BykVars() {}

    private static Set<String> names(List<Variable> variables) {
        Set<String> result = new LinkedHashSet<>();
        for (Variable variable : variables) {
            result.add(variable.name());
        }
        return result;
    }

    static boolean isAliasOrTapFile(String name) {
        return name.endsWith(".byk.json") || name.equals("byk.tap.json");
    }

    static Set<String> declaredVariables(PsiFile file) {
        Set<String> names = new LinkedHashSet<>();
        if (!(file instanceof JsonFile jsonFile)) {
            return names;
        }
        JsonValue top = jsonFile.getTopLevelValue();
        if (!(top instanceof JsonObject root)) {
            return names;
        }
        JsonProperty varProperty = root.findProperty("--var");
        if (varProperty == null || !(varProperty.getValue() instanceof JsonObject varObject)) {
            return names;
        }
        for (JsonProperty property : varObject.getPropertyList()) {
            String name = property.getName();
            if (name != null && VARIABLE_NAME.matcher(name).matches() && !RESERVED_NAMES.contains(name)) {
                names.add(name);
            }
        }
        return names;
    }
}
