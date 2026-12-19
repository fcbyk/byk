package com.fcbyk.byk;

import com.intellij.notification.NotificationGroupManager;
import com.intellij.notification.NotificationType;
import com.intellij.openapi.project.Project;

final class BykNotifications {

    private static final String GROUP_ID = "BYK";

    private BykNotifications() {}

    static void error(Project project, String message) {
        notify(project, message, NotificationType.ERROR);
    }

    static void warning(Project project, String message) {
        notify(project, message, NotificationType.WARNING);
    }

    static void info(Project project, String message) {
        notify(project, message, NotificationType.INFORMATION);
    }

    private static void notify(Project project, String message, NotificationType type) {
        NotificationGroupManager.getInstance()
                .getNotificationGroup(GROUP_ID)
                .createNotification(message, type)
                .notify(project);
    }
}
