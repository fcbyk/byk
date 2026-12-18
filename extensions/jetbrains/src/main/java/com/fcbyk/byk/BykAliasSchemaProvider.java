package com.fcbyk.byk;

import com.intellij.openapi.vfs.VirtualFile;
import org.jetbrains.annotations.NotNull;

public class BykAliasSchemaProvider extends BykSchemaProvider {

    @Override
    String schemaResource() {
        return "schemas/byk-alias.json";
    }

    @Override
    public boolean isAvailable(@NotNull VirtualFile file) {
        return file.getName().endsWith(".byk.json");
    }

    @NotNull
    @Override
    public String getName() {
        return "byk-alias";
    }
}