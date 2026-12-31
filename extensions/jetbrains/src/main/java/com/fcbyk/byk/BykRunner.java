package com.fcbyk.byk;

import com.intellij.execution.ExecutionException;
import com.intellij.execution.configurations.GeneralCommandLine;
import com.intellij.execution.executors.DefaultRunExecutor;
import com.intellij.execution.filters.TextConsoleBuilderFactory;
import com.intellij.execution.process.ColoredProcessHandler;
import com.intellij.execution.process.ProcessAdapter;
import com.intellij.execution.process.ProcessEvent;
import com.intellij.execution.process.ProcessHandler;
import com.intellij.execution.process.ProcessTerminatedListener;
import com.intellij.execution.ui.ConsoleView;
import com.intellij.execution.ui.ConsoleViewContentType;
import com.intellij.execution.ui.RunContentDescriptor;
import com.intellij.execution.ui.RunContentManager;
import com.intellij.icons.AllIcons;
import com.intellij.json.psi.JsonValue;
import com.intellij.openapi.application.ApplicationManager;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.util.SystemInfo;
import com.intellij.terminal.ui.TerminalWidget;
import com.intellij.util.EnvironmentUtil;
import org.jetbrains.annotations.NotNull;
import org.jetbrains.annotations.Nullable;
import org.jetbrains.plugins.terminal.TerminalProjectOptionsProvider;
import org.jetbrains.plugins.terminal.TerminalToolWindowManager;

import java.io.File;
import java.io.IOException;
import java.nio.charset.Charset;
import java.nio.file.Files;
import java.nio.file.InvalidPathException;
import java.nio.file.Path;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Runs aliases in the Run tool window, or in the Terminal when byk needs a TTY. */
final class BykRunner {

    private BykRunner() {}

    static void runAlias(Project project, BykAliases.Address address, Path fileDir) {
        ApplicationManager.getApplication().executeOnPooledThread(() -> {
            Path binary = BykBinary.resolve();
            if (binary == null) {
                ui(project, () -> BykNotifications.error(project,
                        "未找到 byk 二进制，无法执行别名。请先安装 byk 并确保它在 PATH 中。"));
                return;
            }
            BykResolve.Result resolved = BykResolve.resolve(binary, address, fileDir);
            boolean interactive = resolved != null && resolved.interactive();
            ui(project, () -> {
                if (interactive) {
                    runInTerminal(project, address, fileDir, binary);
                } else {
                    runBykInConsole(project, address, fileDir, binary);
                }
            });
        });
    }

    static void runDirect(Project project, BykAliases.Address address, JsonValue rawValue, Path fileDir) {
        // PSI is only readable on the EDT; resolve the raw fallback before going async.
        BykAliases.RawCommand raw = BykAliases.rawCommand(rawValue);
        List<String> rawSequence = BykAliases.sequencePaths(rawValue);
        ApplicationManager.getApplication().executeOnPooledThread(() -> {
            Path binary = BykBinary.resolve();
            BykResolve.Result resolved = binary == null ? null : BykResolve.resolve(binary, address, fileDir);
            ui(project, () -> finishDirect(project, address, fileDir, binary, resolved, raw, rawSequence));
        });
    }

    private static void finishDirect(Project project, BykAliases.Address address, Path fileDir,
                                     @Nullable Path binary, @Nullable BykResolve.Result resolved,
                                     @Nullable BykAliases.RawCommand raw,
                                     @Nullable List<String> rawSequence) {
        if (resolved != null && binary != null) {
            if (resolved.sequence() != null) {
                if (resolved.interactive()) {
                    runInTerminal(project, address, fileDir, binary);
                } else {
                    runBykInConsole(project, address, fileDir, binary);
                }
                return;
            }
            if (resolved.interactive()) {
                BykNotifications.info(project, "\"" + address.label() + "\" 需要交互输入，改用终端中的 byk 执行");
                runInTerminal(project, address, fileDir, binary);
                return;
            }
            if (resolved.argv() != null) {
                runDirectArgvInConsole(
                        project,
                        resolved.argv(),
                        pathOrFallback(resolved.cwd(), fileDir),
                        resolved.paths(),
                        address.label() + " (direct)");
            } else {
                runDirectInConsole(
                        project,
                        resolved.command(),
                        pathOrFallback(resolved.cwd(), fileDir),
                        resolved.paths(),
                        address.label() + " (direct)");
            }
            return;
        }

        if (rawSequence != null) {
            if (binary == null) {
                BykNotifications.error(project,
                        "\"" + address.label() + "\" 是顺序执行别名，只能由 byk 执行，但未找到 byk 二进制");
                return;
            }
            runBykInConsole(project, address, fileDir, binary);
            return;
        }

        if (raw == null) {
            BykNotifications.error(project, binary != null
                    ? "无法解析别名 \"" + address.label() + "\"，且 byk 未能解析它"
                    : "无法解析别名 \"" + address.label() + "\"：未找到 byk 二进制");
            return;
        }
        if ("interactive".equals(raw.mode())) {
            if (binary == null) {
                BykNotifications.error(project,
                        "\"" + address.label() + "\" 是交互别名，只能由 byk 执行，但未找到 byk 二进制");
                return;
            }
            runInTerminal(project, address, fileDir, binary);
            return;
        }

        BykNotifications.warning(project, binary != null
                ? "byk 解析不可用，直接运行原始命令（未做变量/占位符解析）"
                : "未找到 byk 二进制，直接运行原始命令（未做变量/占位符解析）");
        Path cwd = raw.cwd() == null ? fileDir : resolveCwd(raw.cwd(), fileDir);
        if (raw.argv() != null) {
            runDirectArgvInConsole(project, raw.argv(), cwd, List.of(), address.label() + " (direct)");
        } else {
            runDirectInConsole(project, raw.command(), cwd, List.of(), address.label() + " (direct)");
        }
    }

    private static void runBykInConsole(Project project, BykAliases.Address address, Path fileDir, Path binary) {
        GeneralCommandLine commandLine = new GeneralCommandLine(binary.toString(), "alias.run", address.filePath());
        for (String word : address.words()) {
            commandLine.addParameter(word);
        }
        commandLine.withWorkDirectory(fileDir.toFile());
        commandLine.withEnvironment(shellEnvironment());
        String echo = "byk alias.run " + address.filePath()
                + (address.words().isEmpty() ? "" : " " + String.join(" ", address.words()));
        runInConsole(project, address.label(), echo, commandLine, null);
    }

    private static void runDirectInConsole(Project project, String command, Path cwd, List<String> paths,
                                           String tabName) {
        Path tempScript = null;
        GeneralCommandLine commandLine;
        if (SystemInfo.isWindows) {
            try {
                tempScript = Files.createTempFile("byk-", ".cmd");
                Files.writeString(tempScript, "@echo off\r\n" + command + "\r\n", nativeCharset());
            } catch (IOException e) {
                BykNotifications.error(project, "无法创建临时脚本：" + e.getMessage());
                return;
            }
            commandLine = new GeneralCommandLine("cmd.exe", "/d", "/s", "/c", tempScript.toString());
        } else {
            commandLine = new GeneralCommandLine("sh", "-c", command);
        }
        commandLine.withWorkDirectory(cwd.toFile());
        commandLine.withEnvironment(environmentWithPaths(paths));
        runInConsole(project, tabName, command, commandLine, tempScript);
    }

    private static void runDirectArgvInConsole(Project project, List<String> argv, Path cwd, List<String> paths,
                                               String tabName) {
        GeneralCommandLine commandLine = new GeneralCommandLine(argv);
        commandLine.withWorkDirectory(cwd.toFile());
        commandLine.withEnvironment(environmentWithPaths(paths));
        runInConsole(project, tabName, String.join(" ", argv), commandLine, null);
    }

    private static Map<String, String> environmentWithPaths(List<String> paths) {
        Map<String, String> env = shellEnvironment();
        if (!paths.isEmpty()) {
            String key = pathEnvKey(env);
            String existing = env.getOrDefault(key, "");
            String prefix = String.join(File.pathSeparator, paths);
            env.put(key, existing.isEmpty() ? prefix : prefix + File.pathSeparator + existing);
        }
        return env;
    }

    private static void runInConsole(Project project, String tabName, String echo, GeneralCommandLine commandLine,
                                     @Nullable Path tempFile) {
        ConsoleView console = TextConsoleBuilderFactory.getInstance().createBuilder(project).getConsole();
        console.print("> " + echo + "\n", ConsoleViewContentType.SYSTEM_OUTPUT);

        ProcessHandler handler;
        try {
            handler = new ColoredProcessHandler(commandLine);
        } catch (ExecutionException e) {
            deleteQuietly(tempFile);
            BykNotifications.error(project, "启动失败：" + e.getMessage());
            return;
        }
        if (tempFile != null) {
            handler.addProcessListener(new ProcessAdapter() {
                @Override
                public void processTerminated(@NotNull ProcessEvent event) {
                    deleteQuietly(tempFile);
                }
            });
            tempFile.toFile().deleteOnExit();
        }

        console.attachToProcess(handler);
        ProcessTerminatedListener.attach(handler, project);
        RunContentDescriptor descriptor = new RunContentDescriptor(
                console,
                handler,
                console.getComponent(),
                tabName,
                AllIcons.RunConfigurations.Application);
        descriptor.setActivateToolWindowWhenAdded(true);
        RunContentManager.getInstance(project).showRunContent(DefaultRunExecutor.getRunExecutorInstance(), descriptor);
        handler.startNotify();
    }

    private static void runInTerminal(Project project, BykAliases.Address address, Path fileDir, Path binary) {
        try {
            TerminalWidget widget = TerminalToolWindowManager.getInstance(project)
                    .createShellWidget(fileDir.toString(), address.label(), true, false);
            if (widget == null) {
                BykNotifications.error(project, "无法打开终端");
                return;
            }
            String shellPath = widget.getShellCommand().isEmpty()
                    ? null
                    : widget.getShellCommand().get(0);
            if (shellPath == null) {
                try {
                    shellPath = TerminalProjectOptionsProvider.getInstance(project).getShellPath();
                } catch (RuntimeException ignored) {
                    // fall back to POSIX quoting
                }
            }
            String command = BykShell.command(shellPath, binary.toString(), address.filePath(), address.words());
            widget.sendCommandToExecute(command);
        } catch (Exception e) {
            BykNotifications.error(project, "无法在终端中运行：" + e.getMessage());
        }
    }

    private static Map<String, String> shellEnvironment() {
        Map<String, String> env = EnvironmentUtil.getEnvironmentMap();
        return env == null ? new HashMap<>() : new HashMap<>(env);
    }

    private static void ui(Project project, Runnable task) {
        ApplicationManager.getApplication().invokeLater(() -> {
            if (!project.isDisposed()) {
                task.run();
            }
        });
    }

    static Path resolveCwd(String rawCwd, Path configDir) {
        String expanded = expandHome(rawCwd.trim());
        try {
            Path path = Path.of(expanded);
            return (path.isAbsolute() ? path : configDir.resolve(path)).normalize();
        } catch (InvalidPathException e) {
            return configDir;
        }
    }

    private static Path pathOrFallback(String raw, Path fallback) {
        try {
            return Path.of(raw);
        } catch (InvalidPathException e) {
            return fallback;
        }
    }

    private static String expandHome(String path) {
        String home = System.getProperty("user.home");
        if (path.equals("~")) {
            return home;
        }
        if (path.startsWith("~/") || path.startsWith("~\\")) {
            return home + path.substring(1);
        }
        return path;
    }

    private static String pathEnvKey(Map<String, String> env) {
        for (String key : env.keySet()) {
            if (key.equalsIgnoreCase("PATH")) {
                return key;
            }
        }
        return "PATH";
    }

    private static Charset nativeCharset() {
        String name = System.getProperty("native.encoding");
        if (name == null || name.isEmpty()) {
            name = System.getProperty("sun.jnu.encoding");
        }
        if (name == null || name.isEmpty()) {
            return Charset.defaultCharset();
        }
        try {
            return Charset.forName(name);
        } catch (RuntimeException ignored) {
            return Charset.defaultCharset();
        }
    }

    private static void deleteQuietly(@Nullable Path file) {
        if (file == null) {
            return;
        }
        try {
            Files.deleteIfExists(file);
        } catch (IOException ignored) {
            // best effort
        }
    }
}
