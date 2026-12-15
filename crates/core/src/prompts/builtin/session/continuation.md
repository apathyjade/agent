---
id: session.continuation
title: 会话续跑简报
category: session
description: 回合内自动续跑时注入的当前进度与剩余项简报。
---
[续跑简报]
目标：{{goal}}
已完成：{{completed}}
未完成：{{pending}}
最近失败：{{last_failure}}
剩余回合：{{remaining_turns}}
当前段：{{segment_no}}/{{max_segments}}

请接着未完成项继续执行：先处理最近失败（若存在）并定位根因，改动后立即构建/测试验证；不要重复已完成的工作。若已实际完成目标，直接给出结果与验证证据。
