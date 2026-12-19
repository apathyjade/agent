---
type: task
status: 已归档
verified: 42dcd07
completed: 2026-12-20
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#7
change: store-type-subscriptions
---
# store 类型/订阅/事件总线治理

消除 StateCreator<any>，缩小高频组件订阅粒度，gitSlice 监听随生命周期管理，CustomEvent 改为 store 动作，修正 InstallProgressBar effect。
