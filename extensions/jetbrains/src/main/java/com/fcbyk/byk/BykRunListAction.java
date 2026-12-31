package com.fcbyk.byk;

import com.intellij.json.psi.JsonFile;
import com.intellij.openapi.actionSystem.AnActionEvent;
import com.intellij.openapi.ui.popup.IPopupChooserBuilder;
import com.intellij.openapi.ui.popup.JBPopupFactory;
import com.intellij.ui.ColoredListCellRenderer;
import com.intellij.ui.SimpleTextAttributes;
import org.jetbrains.annotations.NotNull;

import javax.swing.JList;
import java.util.List;

/** Shows every runnable alias in the file and runs the one picked from the list. */
public class BykRunListAction extends BykAliasAction {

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
        List<BykAliases.Item> items = BykAliases.flatten(jsonFile, filePath);
        if (items.isEmpty()) {
            BykNotifications.info(context.project, "没有找到可执行的别名");
            return;
        }

        IPopupChooserBuilder<BykAliases.Item> builder = JBPopupFactory.getInstance()
                .createPopupChooserBuilder(items);
        builder.setTitle("BYK 别名列表");
        builder.setRenderer(new ColoredListCellRenderer<>() {
            @Override
            protected void customizeCellRenderer(@NotNull JList<? extends BykAliases.Item> list,
                                                 BykAliases.Item value, int index, boolean selected,
                                                 boolean hasFocus) {
                append(value.label(), SimpleTextAttributes.REGULAR_ATTRIBUTES);
                if (!value.description().isEmpty()) {
                    append("  " + value.description(), SimpleTextAttributes.GRAYED_ATTRIBUTES);
                }
            }
        });
        builder.setNamerForFiltering(item -> item.label() + " " + item.description());
        builder.setFilterAlwaysVisible(true);
        builder.setResizable(true);
        builder.setVisibleRowCount(Math.min(items.size(), 12));
        builder.setItemChosenCallback(item -> BykRunner.runAlias(context.project, item.address(), context.dir()));
        builder.createPopup().showInBestPositionFor(e.getDataContext());
    }
}
