---
type: task
status: 待办
req: "[[prd/architecture-optimization]]"
id: architecture-optimization#4
---
# 连接层可靠性

修复桌面端握手与事件订阅之间的事件缺口、客户端关闭竞态，给 outbox 加界、断开连接及时摘订阅并支持 daemon 优雅停机。
