---
type: task
status: 已归档
verified: bb76200
completed: 2026-12-06
req: "[[design/2026-12-06-session-send-immediate-persist]]"
change: session-send-immediate-persist
id: session-plan-model-inherit#3
---
# 去掉注册表自动推导的全局默认模型，兜底只认系统设置

`ProviderRegistry` 构造时用 `default_model(models)` 猜默认（`is_default` 或列表第一个可用模型），导致没配 `model_id` 的调用悄悄打到别的 provider。

- 注册表构造不再推导默认；新增 `set_default_model_id`，兜底模型只由系统设置 `AppConfig::default_model` 提供。
- `default_model_id(models)` 校验设置里的模型仍在可用清单内；被删除或禁用时清空，不指向失效 id。
- 启动、provider/模型配置变更（`resync_registry`）、`set_default_model` 命令三处都同步注册表默认；设置后立即生效。
- 新增两个注册表单测：不再自动推导默认、显式设置（含空值）生效。
