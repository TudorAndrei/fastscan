// The local side of synchronization. src/storage/replica.ts implements it on the document
// store; the sync engine (engine.ts) uses only this interface.

import type { DocumentRecord, FolderRecord } from "../lib/types";
import type { PlannedDocument } from "../storage/backup";

export interface LocalDocument {
  id: string;
  title: string;
  updatedAt: Date;
}

export interface ExportedDocument {
  record: DocumentRecord;
  /** Files in the remote layout (layout.ts), without the manifest. */
  files: { path: string; data: Blob }[];
}

export interface LocalReplica {
  listDocuments(): Promise<LocalDocument[]>;
  exportDocument(id: string): Promise<ExportedDocument | undefined>;
  /**
   * Stores a validated remote document with its ids. With `expectedUpdatedAt` null the
   * document must not exist; otherwise the stored version must still have that `updatedAt`
   * (milliseconds). Returns false, and changes nothing, when that check fails.
   */
  applyDocument(document: PlannedDocument, expectedUpdatedAt: number | null): Promise<boolean>;
  /** Deletes the document if it still has `expectedUpdatedAt`. Returns false otherwise. */
  deleteDocument(id: string, expectedUpdatedAt: number): Promise<boolean>;
  /** Copies a document with new ids and the given title. Returns the new id. */
  copyDocument(id: string, title: string): Promise<string>;
  listFolders(): Promise<FolderRecord[]>;
  /** Creates the folder with its id, or renames it. Rejects when another folder has the name. */
  putFolder(folder: FolderRecord): Promise<void>;
  /** Deletes the folder; its documents move out of it. */
  deleteFolder(id: string): Promise<void>;
}
