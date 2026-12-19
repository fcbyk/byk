package com.fcbyk.byk;

import com.intellij.execution.configurations.PathEnvironmentVariableUtil;
import com.intellij.openapi.util.SystemInfo;

import java.io.File;
import java.nio.file.Files;
import java.nio.file.Path;

/** Resolves the byk executable the same way the IDE shell would see it. */
final class BykBinary {

    private BykBinary() {}

    static Path resolve() {
        File found = PathEnvironmentVariableUtil.findExecutableInPathOnAnyOS("byk");
        if (found != null && found.isFile()) {
            return found.toPath();
        }
        // The install script puts the binary here even when a GUI-launched IDE
        // has not loaded the user's shell PATH.
        String name = SystemInfo.isWindows ? "byk.exe" : "byk";
        Path fallback = Path.of(System.getProperty("user.home"), ".byk", "bin", name);
        if (Files.isRegularFile(fallback) && Files.isExecutable(fallback)) {
            return fallback;
        }
        return null;
    }
}
