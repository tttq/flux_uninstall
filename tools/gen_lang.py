# -*- coding: utf-8 -*-
"""Generate Flux Uninstall language XML files.

The layout mirrors the original application's per-locale files one-for-one, so
an original .lng/.xml dropped into crates/geek-core/lang keeps working.
"""

import os
import sys

LANG_DIR = os.path.join(
    os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
    "crates",
    "flux_uninstall-core",
    "lang",
)

# Ordered (section, key) layout, identical to en.xml.
LAYOUT = [
    ("MainMenu", "mnuFile"),
    ("MainMenu", "mnuFileExport"),
    ("MainMenu", "mnuFileExit"),
    ("MainMenu", "mnuAction"),
    ("MainMenu", "mnuActionUninstall"),
    ("MainMenu", "mnuActionModify"),
    ("MainMenu", "mnuActionDelete"),
    ("MainMenu", "mnuActionDeleteBatch"),
    ("MainMenu", "mnuActionRemoveEntry"),
    ("MainMenu", "mnuActionRemoveEntryBatch"),
    ("MainMenu", "mnuActionJumpToRegistry"),
    ("MainMenu", "mnuActionJumpToProgramFolder"),
    ("MainMenu", "mnuActionJumpToWebSite"),
    ("MainMenu", "mnuActionOpenWindowsStore"),
    ("MainMenu", "mnuActionBrowseLocation"),
    ("MainMenu", "mnuActionBrowseSource"),
    ("MainMenu", "mnuActionGoogleFor"),
    ("MainMenu", "mnuView"),
    ("MainMenu", "mnuViewDesktopApps"),
    ("MainMenu", "mnuViewWinStoreApps"),
    ("MainMenu", "mnuViewRefresh"),
    ("MainMenu", "mnuViewListColumnsReset"),
    ("MainMenu", "mnuViewColorScheme"),
    ("MainMenu", "mnuViewColorSchemeAuto"),
    ("MainMenu", "mnuViewColorSchemeLight"),
    ("MainMenu", "mnuViewColorSchemeDark"),
    ("MainMenu", "mnuViewLanguage"),
    ("MainMenu", "mnuHelp"),
    ("MainMenu", "mnuHelpAbout"),
    ("MainMenu", "mnuHelpHomePage"),
    ("ListCtrl", "columnProgramName"),
    ("ListCtrl", "columnSize"),
    ("ListCtrl", "columnInstallationDate"),
    ("ListCtrl", "staticLoading"),
    ("ListCtrl", "staticNoItemsMatchingFilterTip"),
    ("ListCtrl", "staticNoProgramsInCategory"),
    ("ListCtrl", "mark32bitItem"),
    ("ExplorerBar", "itemShortSearchTip"),
    ("UninstallWizard", "statusScanning"),
    ("UninstallWizard", "statusLeftOverTracesFound"),
    ("UninstallWizard", "staticScanStatusGeneratingTracesList"),
    ("UninstallWizard", "statusNothingFound"),
    ("UninstallWizard", "statusAllTracesRemoved"),
    ("UninstallWizard", "statusDeletingProgramTraces"),
    ("UninstallWizard", "statusStoppingRemoval"),
    ("UninstallWizard", "treeItemFileSystem"),
    ("UninstallWizard", "treeItemRegistry"),
    ("UninstallWizard", "treeItemPopopMenuBrowse"),
    ("UninstallWizard", "btnFinish"),
    ("UninstallWizard", "btnCancel"),
    ("UninstallWizard", "btnClose"),
    ("DlgAbout", "DlgAboutCaption"),
    ("Messages", "msgUninstallFailed"),
    ("Messages", "msgForceRemovalQuestion"),
    ("Messages", "msgRemoveEntryQuestion"),
    ("Messages", "msgCancelWizard"),
    ("Messages", "msgRemoveEntryFailed"),
    ("Messages", "msgNewVersionAvailable"),
    ("Messages", "msgNewVersionAvailable2"),
    ("ProVersion", "statusMessage"),
    ("ProVersion", "WhatsCool"),
    ("ProVersion", "Feature1"),
    ("ProVersion", "Feature2"),
    ("ProVersion", "Feature3"),
    ("ProVersion", "Feature4"),
    ("ProVersion", "Feature5"),
    ("ProVersion", "buttonUpgrade"),
    ("HTMLReport", "htmlFiles"),
    ("HTMLReport", "allFiles"),
    ("HTMLReport", "generatedByOn"),
    ("HTMLReport", "installedPrograms"),
    ("Misc", "btnOK"),
    ("Misc", "btnCancel"),
    ("Misc", "btnHelp"),
    ("Misc", "btnYes"),
    ("Misc", "btnNo"),
    ("Misc", "btnClose"),
    ("Misc", "statusTotalInfo"),
    ("Misc", "statusUnknown"),
    ("Misc", "WindowsUpdatesText"),
]

ZH_CN = {
    "mnuFile": "文件(&F)",
    "mnuFileExport": "导出为 HTML(&E)...",
    "mnuFileExit": "退出(&X)",
    "mnuAction": "操作(&A)",
    "mnuActionUninstall": "卸载(&U)...",
    "mnuActionModify": "修改(&M)...",
    "mnuActionDelete": "强制删除",
    "mnuActionDeleteBatch": "批量强制删除",
    "mnuActionRemoveEntry": "删除条目(&E)",
    "mnuActionRemoveEntryBatch": "批量删除条目(&E)",
    "mnuActionJumpToRegistry": "注册表项(&R)",
    "mnuActionJumpToProgramFolder": "安装目录(&I)",
    "mnuActionJumpToWebSite": "程序网站(&P)",
    "mnuActionOpenWindowsStore": "在 Microsoft Store 中打开",
    "mnuActionBrowseLocation": "浏览位置...",
    "mnuActionBrowseSource": "浏览来源...",
    "mnuActionGoogleFor": "Google 搜索",
    "mnuView": "视图(&V)",
    "mnuViewDesktopApps": "桌面程序",
    "mnuViewWinStoreApps": "Microsoft Store 应用",
    "mnuViewRefresh": "刷新(&R)",
    "mnuViewListColumnsReset": "重置列",
    "mnuViewColorScheme": "配色方案",
    "mnuViewColorSchemeAuto": "跟随 Windows 浅色/深色模式",
    "mnuViewColorSchemeLight": "浅色模式(默认)",
    "mnuViewColorSchemeDark": "深色模式",
    "mnuViewLanguage": "界面语言",
    "mnuHelp": "帮助(&H)",
    "mnuHelpAbout": "关于(&A)...",
    "mnuHelpHomePage": "主页(&H)",
    "columnProgramName": "程序名称",
    "columnSize": "大小",
    "columnInstallationDate": "安装日期",
    "staticLoading": "正在载入,请稍候...",
    "staticNoItemsMatchingFilterTip": "没有匹配的项目,按 ESC 重置",
    "staticNoProgramsInCategory": "似乎没有安装 Microsoft Store 应用",
    "mark32bitItem": "(32 位)",
    "itemShortSearchTip": "输入以查找程序",
    "statusScanning": "正在扫描残留文件、文件夹和注册表项...",
    "statusLeftOverTracesFound": "发现一些残留痕迹!",
    "staticScanStatusGeneratingTracesList": "正在生成痕迹列表...",
    "statusNothingFound": "未发现残留痕迹。",
    "statusAllTracesRemoved": "所有痕迹已删除",
    "statusDeletingProgramTraces": "正在删除程序痕迹...",
    "statusStoppingRemoval": "正在停止删除...",
    "treeItemFileSystem": "文件系统(%d 项)",
    "treeItemRegistry": "注册表(%d 项)",
    "treeItemPopopMenuBrowse": "浏览...",
    "btnFinish": "完成",
    "btnCancel": "取消",
    "btnClose": "关闭",
    "DlgAboutCaption": "关于 Flux Uninstall",
    "msgUninstallFailed": "卸载过程失败。\n是否要从注册表中清除此程序条目并清理其文件?",
    "msgForceRemovalQuestion": "确定要强制删除此程序吗?",
    "msgRemoveEntryQuestion": "确定要删除此条目吗?",
    "msgCancelWizard": "已找到的残留不会被删除。关闭向导吗?",
    "msgRemoveEntryFailed": "删除此项目的注册表项失败。\n可能是没有足够的访问权限。",
    "msgNewVersionAvailable": "发现新版本 %s",
    "msgNewVersionAvailable2": "Flux Uninstall 有新版本!点击确定访问网站下载最新版本。",
    "statusMessage": "升级到 PRO 版本",
    "WhatsCool": "PRO 版本的亮点:",
    "Feature1": "实时安装监视器",
    "Feature2": "彻底完整地卸载",
    "Feature3": "启动项管理",
    "Feature4": "现代界面与技术支持",
    "Feature5": "批量删除",
    "buttonUpgrade": "升级",
    "htmlFiles": "HTML 文件",
    "allFiles": "所有文件",
    "generatedByOn": "由 %s 于 %s 生成",
    "installedPrograms": "已安装程序(%s)",
    "btnOK": "确定",
    "btnHelp": "帮助",
    "btnYes": "是",
    "btnNo": "否",
    "statusTotalInfo": "共 %d 个程序,合计 %s",
    "statusUnknown": "未知",
    "WindowsUpdatesText": "Windows 更新",
}

ZH_TW = {
    "mnuFile": "檔案(&F)",
    "mnuFileExport": "匯出為 HTML(&E)...",
    "mnuFileExit": "結束(&X)",
    "mnuAction": "動作(&A)",
    "mnuActionUninstall": "解除安裝(&U)...",
    "mnuActionModify": "修改(&M)...",
    "mnuActionDelete": "強制移除",
    "mnuActionDeleteBatch": "批次強制移除",
    "mnuActionRemoveEntry": "移除項目(&E)",
    "mnuActionRemoveEntryBatch": "批次移除項目(&E)",
    "mnuActionJumpToRegistry": "登錄檔項目(&R)",
    "mnuActionJumpToProgramFolder": "安裝資料夾(&I)",
    "mnuActionJumpToWebSite": "程式網站(&P)",
    "mnuActionOpenWindowsStore": "在 Microsoft Store 中開啟",
    "mnuActionBrowseLocation": "瀏覽位置...",
    "mnuActionBrowseSource": "瀏覽來源...",
    "mnuActionGoogleFor": "Google 搜尋",
    "mnuView": "檢視(&V)",
    "mnuViewDesktopApps": "桌面程式",
    "mnuViewWinStoreApps": "Microsoft Store 應用程式",
    "mnuViewRefresh": "重新整理(&R)",
    "mnuViewListColumnsReset": "重設欄位",
    "mnuViewColorScheme": "配色配置",
    "mnuViewColorSchemeAuto": "跟隨 Windows 淺色/深色模式",
    "mnuViewColorSchemeLight": "淺色模式(預設)",
    "mnuViewColorSchemeDark": "深色模式",
    "mnuViewLanguage": "介面語言",
    "mnuHelp": "說明(&H)",
    "mnuHelpAbout": "關於(&A)...",
    "mnuHelpHomePage": "首頁(&H)",
    "columnProgramName": "程式名稱",
    "columnSize": "大小",
    "columnInstallationDate": "安裝日期",
    "staticLoading": "正在載入,請稍候...",
    "staticNoItemsMatchingFilterTip": "沒有符合的項目,按 ESC 重設",
    "staticNoProgramsInCategory": "似乎沒有安裝 Microsoft Store 應用程式",
    "mark32bitItem": "(32 位元)",
    "itemShortSearchTip": "輸入以尋找程式",
    "statusScanning": "正在掃描殘留檔案、資料夾與登錄檔項目...",
    "statusLeftOverTracesFound": "發現一些殘留痕跡!",
    "staticScanStatusGeneratingTracesList": "正在產生痕跡清單...",
    "statusNothingFound": "未發現殘留痕跡。",
    "statusAllTracesRemoved": "所有痕跡已移除",
    "statusDeletingProgramTraces": "正在移除程式痕跡...",
    "statusStoppingRemoval": "正在停止移除...",
    "treeItemFileSystem": "檔案系統(%d 個項目)",
    "treeItemRegistry": "登錄檔(%d 個項目)",
    "treeItemPopopMenuBrowse": "瀏覽...",
    "btnFinish": "完成",
    "btnCancel": "取消",
    "btnClose": "關閉",
    "DlgAboutCaption": "關於 Flux Uninstall",
    "msgUninstallFailed": "解除安裝程序失敗。\n是否要從登錄檔清除此程式項目並清理其檔案?",
    "msgForceRemovalQuestion": "確定要強制移除此程式嗎?",
    "msgRemoveEntryQuestion": "確定要移除此項目嗎?",
    "msgCancelWizard": "已找到的殘留將不會被移除。要關閉精靈嗎?",
    "msgRemoveEntryFailed": "移除此項目的登錄檔項目失敗。\n可能是權限不足。",
    "msgNewVersionAvailable": "發現新版本 %s",
    "msgNewVersionAvailable2": "Flux Uninstall 有新版本!按確定前往網站下載最新版本。",
    "statusMessage": "升級至 PRO 版本",
    "WhatsCool": "PRO 版本的特色:",
    "Feature1": "即時安裝監視器",
    "Feature2": "徹底完整地移除",
    "Feature3": "啟動項目管理",
    "Feature4": "現代介面與技術支援",
    "Feature5": "批次移除",
    "buttonUpgrade": "升級",
    "htmlFiles": "HTML 檔案",
    "allFiles": "所有檔案",
    "generatedByOn": "由 %s 於 %s 產生",
    "installedPrograms": "已安裝程式(%s)",
    "btnOK": "確定",
    "btnHelp": "說明",
    "btnYes": "是",
    "btnNo": "否",
    "statusTotalInfo": "共 %d 個程式,合計 %s",
    "statusUnknown": "未知",
    "WindowsUpdatesText": "Windows 更新",
}

LOCALES = {
    "zh-CN": ("简体中文", ZH_CN),
    "zh-TW": ("繁體中文", ZH_TW),
}


def esc(text):
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def write_locale(code, name, table):
    missing = [k for _, k in LAYOUT if k not in table]
    if missing:
        raise SystemExit(f"{code}: missing keys {missing}")

    lines = ['<?xml version="1.0" encoding="UTF-8"?>', "<LanguageStrings>"]
    lines.append("    <LanguageInfo>")
    lines.append(f"        <locale>{esc(code)}</locale>")
    lines.append(f"        <displayName>{esc(name)}</displayName>")
    lines.append("    </LanguageInfo>")

    section = None
    for sec, key in LAYOUT:
        if sec != section:
            if section is not None:
                lines.append(f"    </{section}>")
            lines.append("")
            lines.append(f"    <{sec}>")
            section = sec
        lines.append(f"        <{key}>{esc(table[key])}</{key}>")
    lines.append(f"    </{section}>")
    lines.append("")
    lines.append("</LanguageStrings>")
    lines.append("")

    path = os.path.join(LANG_DIR, f"{code}.xml")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines))
    print(f"wrote {path} ({len(lines)} lines)")


if __name__ == "__main__":
    wanted = sys.argv[1:] or list(LOCALES)
    for code in wanted:
        if code not in LOCALES:
            raise SystemExit(f"unknown locale {code}")
        name, table = LOCALES[code]
        write_locale(code, name, table)
