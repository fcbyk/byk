package com.fcbyk.byk;

import java.util.List;

/** Builds a command line for the terminal's shell, quoting each argument for that shell. */
final class BykShell {

    private BykShell() {}

    static String command(String shellPath, String executable, String filePath, List<String> words) {
        StringBuilder command = new StringBuilder();
        command.append(quote(executable, shellPath))
                .append(" alias.run ")
                .append(quote(filePath, shellPath));
        for (String word : words) {
            command.append(' ').append(quote(word, shellPath));
        }
        return command.toString();
    }

    static String quote(String arg, String shellPath) {
        if (isPowerShell(shellPath)) {
            return "'" + arg.replace("'", "''") + "'";
        }
        if (isCmd(shellPath)) {
            return "\"" + arg.replace("\"", "\"\"") + "\"";
        }
        return "'" + arg.replace("'", "'\\''") + "'";
    }

    private static String shellName(String shellPath) {
        if (shellPath == null) {
            return "";
        }
        int slash = Math.max(shellPath.lastIndexOf('/'), shellPath.lastIndexOf('\\'));
        return shellPath.substring(slash + 1).toLowerCase();
    }

    private static boolean isPowerShell(String shellPath) {
        String name = shellName(shellPath);
        return name.contains("powershell") || name.equals("pwsh") || name.equals("pwsh.exe");
    }

    private static boolean isCmd(String shellPath) {
        String name = shellName(shellPath);
        return name.equals("cmd") || name.equals("cmd.exe");
    }
}
