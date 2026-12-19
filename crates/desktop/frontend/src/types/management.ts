/** 项目工作区相对 HEAD 的单个文件改动条目。 */
export type ProjectFileChange = {
  path: string;
  status: string;
  staged: boolean;
  additions: number;
  deletions: number;
};

/** 单个文件改动前后的完整内容对，供 diff 阅读器渲染。 */
export type ProjectFilePair = {
  path: string;
  old_content: string;
  new_content: string;
  binary: boolean;
  truncated: boolean;
  old_missing: boolean;
  new_missing: boolean;
};

/** 项目文件树节点，path 为相对项目根的路径。 */
export type ProjectTreeNode = {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  children: ProjectTreeNode[];
};

/** 文件搜索命中项。 */
export type ProjectFileMatch = {
  path: string;
  name: string;
  is_dir: boolean;
};

/** 单个文件的读取结果。 */
export type ProjectFileContent = {
  path: string;
  content: string;
  truncated: boolean;
  binary: boolean;
  size: number;
};
