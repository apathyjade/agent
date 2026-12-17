import { useCallback, useEffect, useState } from 'react';
import { listen } from '@tauri-apps/api/event';
import { Button, Checkbox, Input, Radio } from 'antd';
import { MessageCircleQuestion } from 'lucide-react';
import { rpc } from '../../api/rpc';
import { useStore } from '../../store';
import type { ClarificationOutcome, ClarificationRequest } from '../../types';

interface QuestionAnswer {
  selected: string[];
  freeform: string;
}

/**
 * 非模态澄清面板。请求按到达顺序排队，用户可继续使用聊天区其它功能。
 */
export function ClarificationBar() {
  const [queue, setQueue] = useState<ClarificationRequest[]>([]);
  const [answerState, setAnswerState] = useState<{
    requestId: string | null;
    answers: Record<string, QuestionAnswer>;
  }>({ requestId: null, answers: {} });
  const [submitting, setSubmitting] = useState(false);
  const [submitError, setSubmitError] = useState<string | null>(null);
  const currentSessionId = useStore((state) => state.currentSession?.id);

  const mergeRequests = useCallback((incoming: ClarificationRequest[]) => {
    setQueue((current) => {
      const seen = new Set(current.map((item) => item.id));
      const fresh = incoming.filter((item) => !seen.has(item.id));
      return fresh.length > 0 ? [...current, ...fresh] : current;
    });
  }, []);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let disposed = false;

    listen<ClarificationRequest>('clarification_request', (event) => {
      mergeRequests([event.payload]);
    })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // 事件通道不可用时不影响其它功能。
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [mergeRequests]);

  // 刷新或切换会话后重放该会话尚未回答的澄清请求，避免面板消失后回合永久挂起。
  useEffect(() => {
    if (!currentSessionId) {
      return;
    }
    let disposed = false;
    rpc<ClarificationRequest[]>('clarification.list_pending', { session_id: currentSessionId })
      .then((items) => {
        if (!disposed && Array.isArray(items)) {
          mergeRequests(items);
        }
      })
      .catch(() => {
        // 重放失败不阻塞其它功能；事件通道仍可接收后续请求。
      });
    return () => {
      disposed = true;
    };
  }, [currentSessionId, mergeRequests]);

  const current = queue[0];
  const currentId = current?.id ?? null;

  useEffect(() => {
    setSubmitError(null);
  }, [currentId]);
  const answers =
    currentId !== null && answerState.requestId === currentId ? answerState.answers : {};

  const updateAnswer = useCallback(
    (questionId: string, update: Partial<QuestionAnswer>) => {
      if (currentId === null) {
        return;
      }
      setAnswerState((state) => {
        const currentAnswers = state.requestId === currentId ? state.answers : {};
        const previous = currentAnswers[questionId];
        return {
          requestId: currentId,
          answers: {
            ...currentAnswers,
            [questionId]: {
              selected: update.selected ?? previous?.selected ?? [],
              freeform: update.freeform ?? previous?.freeform ?? '',
            },
          },
        };
      });
    },
    [currentId],
  );

  const isAnswered = (questionId: string) => {
    const answer = answers[questionId];
    return Boolean(answer && (answer.selected.length > 0 || answer.freeform.trim()));
  };
  const canSubmit = Boolean(current?.questions.every((question) => isAnswered(question.id)));

  const respond = useCallback(
    async (outcome: ClarificationOutcome) => {
      if (!current || submitting) {
        return;
      }
      if (outcome.kind === 'answered' && !canSubmit) {
        return;
      }

      setSubmitting(true);
      setSubmitError(null);
      try {
        await rpc('clarification.respond', { id: current.id, outcome });
        setQueue((rest) => rest.slice(1));
      } catch (err) {
        // 保留当前请求并显示可重试错误，避免 RPC 失败时丢失请求导致回合挂起。
        console.error('Failed to respond to clarification:', err);
        setSubmitError('提交失败，请重试。');
      } finally {
        setSubmitting(false);
      }
    },
    [canSubmit, current, submitting],
  );

  const submitAnswers = () => {
    if (!current) {
      return;
    }

    const outcome: ClarificationOutcome = {
      kind: 'answered',
      answers: current.questions.map((question) => {
        const answer = answers[question.id] ?? { selected: [], freeform: '' };
        return {
          question_id: question.id,
          selected: answer.selected,
          ...(answer.freeform.trim() ? { freeform: answer.freeform } : {}),
        };
      }),
    };
    void respond(outcome);
  };

  if (!current) {
    return null;
  }

  return (
    <section
      data-testid="clarification-bar"
      aria-label="澄清问题"
      className="mb-2 rounded-xl border border-gray-200 bg-gray-50/90 px-4 py-3 text-sm text-gray-700 shadow-sm dark:border-gray-700 dark:bg-gray-800/80 dark:text-gray-200"
    >
      <div className="flex items-start gap-3">
        <MessageCircleQuestion
          size={17}
          aria-hidden="true"
          className="mt-0.5 flex-shrink-0 text-gray-500 dark:text-gray-400"
        />
        <div className="min-w-0 flex-1 space-y-3">
          <div className="flex flex-wrap items-center gap-x-2 gap-y-1">
            <h2 className="font-medium text-gray-800 dark:text-gray-100">
              {current.title || '请补充一些信息'}
            </h2>
            {current.session_id && current.session_id !== currentSessionId && (
              <span className="rounded-full bg-gray-200 px-2 py-0.5 text-[11px] text-gray-600 dark:bg-gray-700 dark:text-gray-300">
                来自其它会话
              </span>
            )}
          </div>

          <div className="space-y-3">
            {current.questions.map((question, questionIndex) => {
              const answer = answers[question.id] ?? { selected: [], freeform: '' };
              return (
                <fieldset
                  key={question.id}
                  className="min-w-0 space-y-2"
                  aria-labelledby={`clarification-prompt-${question.id}`}
                >
                  <legend className="sr-only">
                    {question.header || `问题 ${questionIndex + 1}`}
                  </legend>
                  <div
                    id={`clarification-prompt-${question.id}`}
                    className="font-medium text-gray-800 dark:text-gray-100"
                  >
                    {question.header && (
                      <span className="mr-2 text-xs uppercase tracking-wide text-gray-500 dark:text-gray-400">
                        {question.header}
                      </span>
                    )}
                    {question.prompt}
                  </div>

                  {question.multi ? (
                    <Checkbox.Group
                      value={answer.selected}
                      disabled={submitting}
                      onChange={(values) =>
                        updateAnswer(question.id, { selected: values.map(String) })
                      }
                      className="grid gap-2 sm:grid-cols-2"
                    >
                      {question.options.map((option, optionIndex) => (
                        <div
                          key={option.label}
                          className="flex items-start gap-2 rounded-lg border border-gray-200 bg-white px-3 py-2 transition-colors hover:border-gray-300 dark:border-gray-700 dark:bg-gray-900/60 dark:hover:border-gray-500"
                        >
                          <Checkbox
                            data-testid={`clarification-option-${question.id}-${optionIndex}`}
                            value={option.label}
                            className="flex w-full items-start"
                          >
                            <span className="min-w-0">
                              <span className="block">{option.label}</span>
                              {option.description && (
                                <span className="block text-xs text-gray-500 dark:text-gray-400">
                                  {option.description}
                                </span>
                              )}
                            </span>
                          </Checkbox>
                        </div>
                      ))}
                    </Checkbox.Group>
                  ) : (
                    <Radio.Group
                      value={answer.selected[0]}
                      disabled={submitting}
                      onChange={(event) =>
                        updateAnswer(question.id, { selected: [String(event.target.value)] })
                      }
                      className="grid gap-2 sm:grid-cols-2"
                    >
                      {question.options.map((option, optionIndex) => (
                        <div
                          key={option.label}
                          className="flex items-start gap-2 rounded-lg border border-gray-200 bg-white px-3 py-2 transition-colors hover:border-gray-300 dark:border-gray-700 dark:bg-gray-900/60 dark:hover:border-gray-500"
                        >
                          <Radio
                            data-testid={`clarification-option-${question.id}-${optionIndex}`}
                            value={option.label}
                            className="flex w-full items-start"
                          >
                            <span className="min-w-0">
                              <span className="block">{option.label}</span>
                              {option.description && (
                                <span className="block text-xs text-gray-500 dark:text-gray-400">
                                  {option.description}
                                </span>
                              )}
                            </span>
                          </Radio>
                        </div>
                      ))}
                    </Radio.Group>
                  )}

                  {question.allow_freeform && (
                    <Input
                      data-testid={`clarification-freeform-${question.id}`}
                      aria-label={`其他回答：${question.prompt}`}
                      value={answer.freeform}
                      disabled={submitting}
                      placeholder="其他（可补充）"
                      onChange={(event) =>
                        updateAnswer(question.id, { freeform: event.target.value })
                      }
                    />
                  )}
                </fieldset>
              );
            })}
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <Button
              data-testid="clarification-submit"
              size="small"
              type="primary"
              disabled={!canSubmit || submitting}
              loading={submitting}
              onClick={submitAnswers}
            >
              提交回答
            </Button>
            <Button
              data-testid="clarification-skip"
              size="small"
              disabled={submitting}
              onClick={() => void respond({ kind: 'skipped' })}
            >
              跳过
            </Button>
            {queue.length > 1 && (
              <span className="text-xs text-gray-500 dark:text-gray-400">
                还有 {queue.length - 1} 个问题等待回答
              </span>
            )}
            {submitError && (
              <span
                role="alert"
                data-testid="clarification-error"
                className="text-xs text-red-600 dark:text-red-400"
              >
                {submitError}
              </span>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
