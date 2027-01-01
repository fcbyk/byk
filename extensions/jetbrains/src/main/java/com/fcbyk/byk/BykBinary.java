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
        Path fallback = installBin(name);
        if (Files.isRegularFile(fallback) && Files.isExecutable(fallback)) {
            return fallback;
        }
        return null;
    }

    private static Path installBin(String name) {
        String configured = System.getenv("FCBYK_HOME");
        Path home;
        if (configured == null || configured.isBlank()) {
            home = Path.of(System.getProperty("user.home"), ".fcbyk");
        } else {
            String trimmed = configured.trim();
            String userHome = System.getProperty("user.home");
            if (trimmed.equals("~")) {
                home = Path.of(userHome);
            } else if (trimmed.startsWith("~/") || trimmed.startsWith("~\\")) {
                home = Path.of(userHome, trimmed.substring(2));
            } else {
                home = Path.of(trimmed);
            }
        }
        return home.resolve("bin").resolve(name);
    }
}
