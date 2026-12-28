import { useEffect, useState } from 'react';
import ReactDiffViewer, { DiffMethod } from 'react-diff-viewer-continued';
import type { ProjectFilePair } from '../../types';

function isDarkTheme(): boolean {
  return document.documentElement.classList.contains('dark');
}

export function DiffViewer({ path, pair }: { path: string; pair: ProjectFilePair }) {
  const [dark, setDark] = useState(isDarkTheme);

  useEffect(() => {
    const observer = new MutationObserver(() => setDark(isDarkTheme()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['class'] });
    return () => observer.disconnect();
  }, []);

  if (pair.binary) {
    return (
      <p className="px-2 py-1 text-[11px] text-gray-400 dark:text-gray-500" data-path={path}>
        二进制文件，无法预览
      </p>
    );
  }

  const emptyOld = pair.old_missing || pair.old_content === '';
  const emptyNew = pair.new_missing || pair.new_content === '';
  if (emptyOld && emptyNew) {
    return (
      <p className="px-2 py-1 text-[11px] text-gray-400 dark:text-gray-500" data-path={path}>
        无文本差异
      </p>
    );
  }

  return (
    <div data-path={path}>
      {pair.truncated && (
        <p className="px-2 py-1 text-[11px] text-amber-500">文件过大，仅比较前 256KB</p>
      )}
      <ReactDiffViewer
        oldValue={pair.old_content}
        newValue={pair.new_content}
        splitView={false}
        showDiffOnly
        extraLinesSurroundingDiff={3}
        compareMethod={DiffMethod.WORDS}
        useDarkTheme={dark}
      />
    </div>
  );
}
