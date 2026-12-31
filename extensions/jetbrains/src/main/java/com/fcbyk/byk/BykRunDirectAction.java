package com.fcbyk.byk;

import com.intellij.json.psi.JsonFile;
import com.intellij.openapi.actionSystem.AnActionEvent;
import org.jetbrains.annotations.NotNull;

/** Resolves the alias under the caret and runs the command directly, bypassing byk. */
public class BykRunDirectAction extends BykAliasAction {

    @Override
    public void actionPerformed(@NotNull AnActionEvent e) {
        BykEditorContext context = BykEditorContext.from(e);
        if (context == null || !(context.psiFile instanceof JsonFile jsonFile)) {
            return;
        }
        String filePath = BykAliases.addressPath(context.virtualFile.getPath());
        if (filePath == null) {
            BykNotifications.error(context.project, "不是有效的 .byk.json 文件：" + context.virtualFile.getName());
            return;
        }
        int offset = context.caretOffset();
        BykAliases.Hit hit = offset < 0 ? null : BykAliases.findAtCaret(jsonFile, offset, filePath);
        if (hit == null) {
            BykNotifications.info(context.project, "当前行没有可执行的别名");
            return;
        }
        BykRunner.runDirect(context.project, hit.address(), hit.value(), context.dir());
    }
}
