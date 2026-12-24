package com.fcbyk.byk;

import com.google.gson.JsonElement;
import com.google.gson.JsonObject;
import com.google.gson.JsonParser;
import com.intellij.execution.ExecutionException;
import com.intellij.execution.configurations.GeneralCommandLine;
import com.intellij.util.EnvironmentUtil;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.concurrent.TimeUnit;

/**
 * Calls {@code byk --only-resolve} and parses its JSON response.
 *
 * Falls back to the 0.13.0 spelling {@code byk -c resolve} and the 0.12.0
 * spelling {@code byk -c print resolve --json} so users on older releases
 * keep resolve instead of the raw-command warning.
 */
final class BykResolve {

    record Result(String command, List<String> argv, List<String> sequence,
                  String cwd, List<String> paths, String mode, boolean interactive) {}

    private BykResolve() {}

    static Result resolve(Path binary, BykAliases.Address address, Path cwd) {
        String scope = BykAliases.scopeArg(address.scope());
        List<String> onlyResolveArgs = new ArrayList<>(List.of("--only-resolve", "--scope", scope));
        if (!address.words().isEmpty() && address.words().get(0).startsWith("-")) {
            onlyResolveArgs.add("--");
        }
        onlyResolveArgs.addAll(address.words());
        List<String> resolveArgs = new ArrayList<>(List.of("-c", "resolve", "--scope", scope));
        if (!address.words().isEmpty() && address.words().get(0).startsWith("-")) {
            resolveArgs.add("--");
        }
        resolveArgs.addAll(address.words());
        List<String> legacyArgs = new ArrayList<>(List.of("-c", "print", "resolve", "--json", "--scope", scope));
        legacyArgs.addAll(address.words());
        List<List<String>> argSets = List.of(onlyResolveArgs, resolveArgs, legacyArgs);
        for (List<String> prefix : argSets) {
            List<String> args = new ArrayList<>();
            args.add(binary.toString());
            args.addAll(prefix);
            String output = capture(args, cwd, 15);
            if (output == null) {
                continue;
            }
            try {
                Result result = parse(output);
                if (result != null) {
                    return result;
                }
            } catch (RuntimeException ignored) {
                // not JSON — try the next spelling
            }
        }
        return null;
    }

    static Result parse(String json) {
        JsonElement root = JsonParser.parseString(json);
        if (!root.isJsonObject()) {
            return null;
        }
        JsonObject object = root.getAsJsonObject();
        String command = stringField(object, "command");
        String cwd = stringField(object, "cwd");
        List<String> sequence = stringListField(object, "sequence");
        if (cwd == null || (command == null && sequence == null)) {
            return null;
        }
        List<String> paths = new ArrayList<>();
        JsonElement pathsElement = object.get("paths");
        if (pathsElement != null && pathsElement.isJsonArray()) {
            for (JsonElement entry : pathsElement.getAsJsonArray()) {
                if (entry.isJsonPrimitive() && entry.getAsJsonPrimitive().isString()) {
                    paths.add(entry.getAsString());
                }
            }
        }
        boolean interactiveFlag = booleanField(object, "interactive");
        String mode = stringField(object, "mode");
        if (!"normal".equals(mode) && !"interactive".equals(mode) && !"silent".equals(mode)) {
            mode = interactiveFlag ? "interactive" : "normal";
        }
        List<String> argv = stringListField(object, "argv");
        return new Result(command, argv, sequence, cwd, List.copyOf(paths), mode, "interactive".equals(mode));
    }

    private static List<String> stringListField(JsonObject object, String name) {
        JsonElement element = object.get(name);
        if (element == null || !element.isJsonArray()) {
            return null;
        }
        List<String> values = new ArrayList<>();
        for (JsonElement entry : element.getAsJsonArray()) {
            if (!entry.isJsonPrimitive() || !entry.getAsJsonPrimitive().isString()) {
                return null;
            }
            values.add(entry.getAsString());
        }
        return values.isEmpty() ? null : List.copyOf(values);
    }

    private static String stringField(JsonObject object, String name) {
        JsonElement element = object.get(name);
        return element != null && element.isJsonPrimitive() && element.getAsJsonPrimitive().isString()
                ? element.getAsString()
                : null;
    }

    private static boolean booleanField(JsonObject object, String name) {
        JsonElement element = object.get(name);
        return element != null && element.isJsonPrimitive() && element.getAsJsonPrimitive().isBoolean()
                && element.getAsBoolean();
    }

    private static String capture(List<String> args, Path cwd, int timeoutSeconds) {
        GeneralCommandLine commandLine = new GeneralCommandLine(args)
                .withWorkDirectory(cwd.toFile())
                .withEnvironment(new HashMap<>(EnvironmentUtil.getEnvironmentMap()));
        Process process;
        try {
            process = commandLine.createProcess();
        } catch (ExecutionException ignored) {
            return null;
        }

        ByteArrayOutputStream stdout = new ByteArrayOutputStream();
        Thread stdoutReader = new Thread(() -> {
            try {
                process.getInputStream().transferTo(stdout);
            } catch (IOException ignored) {
                // process closed
            }
        }, "byk-resolve-stdout");
        Thread stderrReader = new Thread(() -> {
            try {
                process.getErrorStream().transferTo(OutputStream.nullOutputStream());
            } catch (IOException ignored) {
                // process closed
            }
        }, "byk-resolve-stderr");
        stdoutReader.setDaemon(true);
        stderrReader.setDaemon(true);
        stdoutReader.start();
        stderrReader.start();

        try {
            if (!process.waitFor(timeoutSeconds, TimeUnit.SECONDS)) {
                process.destroyForcibly();
                process.waitFor(1, TimeUnit.SECONDS);
                return null;
            }
            stdoutReader.join(1000);
            stderrReader.join(1000);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            process.destroyForcibly();
            return null;
        }
        if (process.exitValue() != 0) {
            return null;
        }
        return stdout.toString(StandardCharsets.UTF_8);
    }
}
