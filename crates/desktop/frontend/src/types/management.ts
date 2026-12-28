export type ProjectFileChange = {
  path: string;
  status: string;
  staged: boolean;
  additions: number;
  deletions: number;
};

export type ProjectFilePair = {
  path: string;
  old_content: string;
  new_content: string;
  binary: boolean;
  truncated: boolean;
  old_missing: boolean;
  new_missing: boolean;
};

export type ProjectTreeNode = {
  name: string;
  path: string;
  is_dir: boolean;
  size: number;
  children: ProjectTreeNode[];
};

export type ProjectFileMatch = {
  path: string;
  name: string;
  is_dir: boolean;
};

export type ProjectFileContent = {
  path: string;
  content: string;
  truncated: boolean;
  binary: boolean;
  size: number;
};
