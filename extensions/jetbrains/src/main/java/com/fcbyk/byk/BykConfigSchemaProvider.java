package com.fcbyk.byk;

import com.intellij.openapi.vfs.VirtualFile;
import org.jetbrains.annotations.NotNull;

public class BykConfigSchemaProvider extends BykSchemaProvider {

    @Override
    String schemaResource() {
        return "schemas/byk-config.json";
    }

    @Override
    public boolean isAvailable(@NotNull VirtualFile file) {
        return file.getName().equals("byk.config.json");
    }

    @NotNull
    @Override
    public String getName() {
        return "byk-config";
    }
}