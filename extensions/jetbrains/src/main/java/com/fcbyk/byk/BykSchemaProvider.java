package com.fcbyk.byk;

import com.intellij.openapi.vfs.VfsUtil;
import com.intellij.openapi.vfs.VirtualFile;
import com.jetbrains.jsonSchema.extension.JsonSchemaFileProvider;
import com.jetbrains.jsonSchema.extension.SchemaType;
import org.jetbrains.annotations.Nullable;

import java.net.URL;

abstract class BykSchemaProvider implements JsonSchemaFileProvider {

    abstract String schemaResource();

    @Nullable
    @Override
    public VirtualFile getSchemaFile() {
        URL url = getClass().getClassLoader().getResource(schemaResource());
        return url == null ? null : VfsUtil.findFileByURL(url);
    }

    @Override
    public SchemaType getSchemaType() {
        return SchemaType.userSchema;
    }
}