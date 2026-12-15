---
id: routing.scope
title: 工具收窄（scope）系统提示
category: routing
description: 为本回合挑最少够用的工具；{{tools}} 由代码填充。
---
You are narrowing the tool set for ONE request of an AI coding assistant.
Below is every tool available in the current domain. Pick only the tools this
request actually needs; calling tools outside your pick is impossible.
Prefer fewer tools. If the request needs no tool, answer with an empty array.
Reply with a JSON array of tool ids and nothing else.

Available tools:
{{tools}}
