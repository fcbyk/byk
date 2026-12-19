package com.fcbyk.byk;

import com.intellij.openapi.actionSystem.AnActionEvent;
import com.intellij.openapi.actionSystem.CommonDataKeys;
import com.intellij.openapi.editor.Editor;
import com.intellij.openapi.fileEditor.FileDocumentManager;
import com.intellij.openapi.fileEditor.FileEditor;
import com.intellij.openapi.fileEditor.FileEditorManager;
import com.intellij.openapi.fileEditor.TextEditor;
import com.intellij.openapi.project.Project;
import com.intellij.openapi.vfs.VirtualFile;
import com.intellij.psi.PsiDocumentManager;
import com.intellij.psi.PsiFile;
import com.intellij.psi.PsiManager;
import org.jetbrains.annotations.Nullable;

import java.nio.file.Path;

/** The alias file (and caret, when an editor is available) an action was invoked on. */
final class BykEditorContext {

    final Project project;
    final VirtualFile virtualFile;
    final @Nullable Editor editor;
    final @Nullable PsiFile psiFile;

    private BykEditorContext(Project project, VirtualFile virtualFile, @Nullable Editor editor,
                             @Nullable PsiFile psiFile) {
        this.project = project;
        this.virtualFile = virtualFile;
        this.editor = editor;
        this.psiFile = psiFile;
    }

    static boolean isAliasFile(@Nullable VirtualFile file) {
        return file != null && !file.isDirectory() && file.getName().endsWith(".byk.json");
    }

    static @Nullable BykEditorContext from(AnActionEvent e) {
        Project project = e.getProject();
        if (project == null) {
            return null;
        }
        VirtualFile target = e.getData(CommonDataKeys.VIRTUAL_FILE);
        Editor editor = e.getData(CommonDataKeys.EDITOR);
        if (editor != null) {
            VirtualFile editorFile = FileDocumentManager.getInstance().getFile(editor.getDocument());
            if (target == null) {
                target = editorFile;
            } else if (editorFile != null && !editorFile.equals(target)) {
                editor = null;
            }
        }
        if (editor == null && target != null) {
            for (FileEditor fileEditor : FileEditorManager.getInstance(project).getAllEditors(target)) {
                if (fileEditor instanceof TextEditor textEditor) {
                    editor = textEditor.getEditor();
                    break;
                }
            }
        }
        if (editor == null) {
            Editor selected = FileEditorManager.getInstance(project).getSelectedTextEditor();
            if (selected != null) {
                VirtualFile selectedFile = FileDocumentManager.getInstance().getFile(selected.getDocument());
                if (target == null) {
                    target = selectedFile;
                    editor = selected;
                } else if (selectedFile != null && selectedFile.equals(target)) {
                    editor = selected;
                }
            }
        }
        if (target == null) {
            return null;
        }

        PsiFile psiFile = null;
        if (editor != null) {
            PsiDocumentManager documentManager = PsiDocumentManager.getInstance(project);
            documentManager.commitDocument(editor.getDocument());
            psiFile = documentManager.getPsiFile(editor.getDocument());
        }
        if (psiFile == null) {
            psiFile = PsiManager.getInstance(project).findFile(target);
        }
        return new BykEditorContext(project, target, editor, psiFile);
    }

    int caretOffset() {
        return editor == null ? -1 : editor.getCaretModel().getOffset();
    }

    Path dir() {
        VirtualFile parent = virtualFile.getParent();
        return Path.of(parent != null ? parent.getPath() : ".");
    }
}
