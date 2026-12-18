package com.fcbyk.byk;

import com.intellij.openapi.vfs.VirtualFile;
import org.jetbrains.annotations.NotNull;

public class BykTapSchemaProvider extends BykSchemaProvider {

    @Override
    String schemaResource() {
        return "schemas/byk-tap.json";
    }

    @Override
    public boolean isAvailable(@NotNull VirtualFile file) {
        return file.getName().equals("byk.tap.json");
    }

    @NotNull
    @Override
    public String getName() {
        return "byk-tap";
    }
}