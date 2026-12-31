package com.fcbyk.byk;

import com.intellij.json.psi.JsonFile;
import com.intellij.openapi.actionSystem.AnActionEvent;
import org.jetbrains.annotations.NotNull;

/** Runs the alias under the caret through the byk CLI. */
public class BykRunAliasAction extends BykAliasAction {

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
        BykRunner.runAlias(context.project, hit.address(), context.dir());
    }
}
