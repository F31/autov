export const SUPPORTED_LOCALES = Object.freeze(["zh-CN", "en"]);

const messages = {
  "zh-CN": {
    "app.title": "映序工作台",
    "app.subtitle": "读取已保存的本地项目",
    "nav.brief": "创作方案",
    "nav.storyboard": "脚本分镜",
    "nav.animation": "动画编辑",
    "nav.timeline": "时间轴",
    "projects.label": "项目",
    "projects.none": "暂无项目",
    "projects.choose": "选择项目",
    "status.loading": "正在读取项目…",
    "status.hostMissing": "Host 未连接，无法读取项目数据",
    "status.loadFailed": "项目数据读取失败",
    "status.retry": "重试",
    "editor.noProject": "请选择项目",
    "editor.revision": "Revision {number}",
    "editor.noRevision": "尚未采用内容",
    "selection.none": "未选择对象",
    "selection.scene": "场景 {id}",
    "selection.object": "对象 {id}",
    "selection.segment": "脚本段 {id}",
    "selection.clip": "片段 {id}",
    "panel.brief": "编辑当前创作方案",
    "panel.storyboard": "编辑当前脚本分镜",
    "panel.animation": "编辑当前动画对象",
    "panel.timeline": "编辑当前时间轴片段",
    "language.label": "语言",
    "drafts.label": "未采用草稿",
    "drafts.count": "{count} 份草稿",
    "drafts.none": "没有未采用草稿",
    "checks.label": "检查问题",
    "checks.count": "{count} 个问题",
    "checks.refresh": "检查当前版本",
    "checks.passed": "当前检查范围通过",
    "checks.blocked": "发现阻断问题",
    "checks.stale": "检查已过期，需重查",
    "checks.notRun": "检查尚未运行",
    "export.label": "导出",
    "export.prepare": "准备导出",
    "export.bound": "已绑定 Revision {number}",
    "export.failed": "导出准备失败",
    "export.confirmFailed": "导出确认失败，请重新检查版本",
    "export.draftWarning": "存在 {count} 份未采用草稿",
    "export.reviewDrafts": "查看草稿",
    "export.continueAdopted": "继续导出已采用版",
    "export.cancel": "取消"
  },
  en: {
    "app.title": "Yingxu Workbench",
    "app.subtitle": "Loaded from saved local projects",
    "nav.brief": "Brief",
    "nav.storyboard": "Storyboard",
    "nav.animation": "Animation",
    "nav.timeline": "Timeline",
    "projects.label": "Projects",
    "projects.none": "No projects yet",
    "projects.choose": "Choose a project",
    "status.loading": "Reading projects…",
    "status.hostMissing": "Host is not connected; project data cannot be loaded",
    "status.loadFailed": "Could not load project data",
    "status.retry": "Retry",
    "editor.noProject": "Choose a project",
    "editor.revision": "Revision {number}",
    "editor.noRevision": "No adopted content yet",
    "selection.none": "No selection",
    "selection.scene": "Scene {id}",
    "selection.object": "Object {id}",
    "selection.segment": "Script segment {id}",
    "selection.clip": "Clip {id}",
    "panel.brief": "Edit the current brief",
    "panel.storyboard": "Edit the current storyboard",
    "panel.animation": "Edit the current animation object",
    "panel.timeline": "Edit the current timeline clip",
    "language.label": "Language",
    "drafts.label": "Unadopted drafts",
    "drafts.count": "{count} drafts",
    "drafts.none": "No unadopted drafts",
    "checks.label": "Check issues",
    "checks.count": "{count} issues",
    "checks.refresh": "Check current version",
    "checks.passed": "Current check scope passed",
    "checks.blocked": "Blocking issues found",
    "checks.stale": "Check is stale; recheck required",
    "checks.notRun": "Checks not run",
    "export.label": "Export",
    "export.prepare": "Prepare export",
    "export.bound": "Bound to Revision {number}",
    "export.failed": "Export preparation failed",
    "export.confirmFailed": "Export confirmation failed; recheck the version",
    "export.draftWarning": "You have {count} unadopted drafts",
    "export.reviewDrafts": "Review drafts",
    "export.continueAdopted": "Continue with adopted version",
    "export.cancel": "Cancel"
  }
};

export function isSupportedLocale(locale) {
  return SUPPORTED_LOCALES.includes(locale);
}

export function messageKeys(locale) {
  return Object.keys(messages[locale] ?? {}).sort();
}

export function t(locale, key, params = {}) {
  const table = isSupportedLocale(locale) ? messages[locale] : messages["zh-CN"];
  const template = table[key] ?? messages["zh-CN"][key];
  if (template === undefined) {
    return key;
  }
  return template.replace(/\{(\w+)\}/g, (match, name) =>
    Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : match
  );
}
