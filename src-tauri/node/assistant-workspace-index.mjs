import { readFile } from "node:fs/promises"
import { join } from "node:path"
import { DatabaseSync } from "node:sqlite"
import { BertTokenizer } from "@xenova/transformers/src/tokenizers.js"
import ort from "onnxruntime-node"

const { InferenceSession, Tensor } = ort
let encoder
let queue = Promise.resolve()
const encoderId = "bge-small-zh-v1.5-int8-75c43b0-chunks-v1"

async function loadEncoder(directory) {
  const [tokenizer, configuration, session] = await Promise.all([
    readFile(join(directory, "tokenizer.json"), "utf8"),
    readFile(join(directory, "tokenizer_config.json"), "utf8"),
    InferenceSession.create(join(directory, "model_quantized.onnx"), {
      executionProviders: ["cpu"],
      intraOpNumThreads: 2
    })
  ])
  return {
    tokenizer: new BertTokenizer(
      JSON.parse(tokenizer),
      JSON.parse(configuration)
    ),
    session
  }
}

// BGE 使用 CLS 向量，分词和推理都在本机进行。
async function embed(directory, texts) {
  const { tokenizer, session } = await (encoder ??= loadEncoder(
    directory
  ).catch((error) => {
    encoder = undefined
    throw error
  }))
  const encoded = tokenizer(texts, {
    padding: true,
    truncation: true,
    max_length: 512
  })
  const inputs = Object.fromEntries(
    session.inputNames.map((name) => {
      const item = encoded[name]
      return [name, new Tensor("int64", item.data, item.dims)]
    })
  )
  const {
    last_hidden_state: { data, dims }
  } = await session.run(inputs)
  const [, sequence, width] = dims
  return texts.map((_, index) => {
    const start = index * sequence * width
    const vector = data.subarray(start, start + width)
    const norm = Math.hypot(...vector)
    return Float32Array.from(vector, (value) => (norm ? value / norm : 0))
  })
}

function chunks(text) {
  const result = []
  let length = 0
  let current = ""
  let firstLine = 1
  const lines = text.split(/\r?\n/)
  for (const [index, line] of lines.entries()) {
    const characters = Array.from(line)
    for (
      let offset = 0;
      offset < Math.max(1, characters.length);
      offset += 300
    ) {
      const piece = characters.slice(offset, offset + 300).join("")
      const count = Math.min(300, characters.length - offset)
      if (length && length + count > 300) {
        result.push({
          start: firstLine,
          end: index + (offset > 0 ? 1 : 0),
          text: current.trim()
        })
        current = ""
        length = 0
      }
      if (!length) firstLine = index + 1
      current += `${piece}\n`
      length += count + 1
    }
  }
  if (current.trim())
    result.push({ start: firstLine, end: lines.length, text: current.trim() })
  return result.filter((chunk) => chunk.text)
}

// 存储 INT8 向量和量化比例，以归一化查询向量计算相似度。
function quantize(vector) {
  const scale = Math.max(...vector.map(Math.abs)) / 127 || 1
  return {
    bytes: new Uint8Array(
      Int8Array.from(vector, (value) => Math.round(value / scale)).buffer
    ),
    scale
  }
}

async function indexAndSearch(storage, directory, snapshot) {
  // 默认工作区沿用已有索引，其他工作区按后端分配的标识分别落盘。
  const id = snapshot.workspaceId ?? "default"
  if (
    id !== "default" &&
    !/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/.test(id)
  )
    throw new Error("工作区索引标识无效")
  const suffix = id === "default" ? "" : `-${id}`
  const db = new DatabaseSync(
    join(storage, `workspace-${encoderId}${suffix}.sqlite`)
  )
  try {
    db.exec(`PRAGMA foreign_keys=ON;
      CREATE TABLE IF NOT EXISTS documents (path TEXT PRIMARY KEY, hash TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS chunks (
        path TEXT NOT NULL REFERENCES documents(path) ON DELETE CASCADE,
        start INTEGER NOT NULL, end INTEGER NOT NULL, text TEXT NOT NULL,
        vector BLOB NOT NULL, scale REAL NOT NULL
      );
      CREATE INDEX IF NOT EXISTS chunks_path ON chunks(path);`)
    const hashes = new Map(
      db
        .prepare("SELECT path,hash FROM documents")
        .all()
        .map((row) => [row.path, row.hash])
    )
    const paths = new Set(snapshot.documents.map((doc) => doc.path))
    const remove = db.prepare("DELETE FROM documents WHERE path=?")
    for (const path of hashes.keys()) {
      if (!paths.has(path)) remove.run(path)
    }
    const insertDoc = db.prepare("INSERT INTO documents VALUES (?,?)")
    const insertChunk = db.prepare("INSERT INTO chunks VALUES (?,?,?,?,?,?)")
    let changed = 0
    let indexedChunks = 0
    let limited = snapshot.truncated
    for (const doc of snapshot.documents) {
      if (hashes.get(doc.path) === doc.hash) continue
      const segments = chunks(doc.text)
      if (indexedChunks + segments.length > 1024 && changed > 0) {
        // 清除旧内容，下次索引继续处理其余文件。
        remove.run(doc.path)
        limited = true
        continue
      }
      const vectors = []
      for (let offset = 0; offset < segments.length; offset += 8) {
        vectors.push(
          ...(await embed(
            directory,
            segments.slice(offset, offset + 8).map((segment) => segment.text)
          ))
        )
      }
      db.exec("BEGIN")
      try {
        remove.run(doc.path)
        insertDoc.run(doc.path, doc.hash)
        for (const [index, segment] of segments.entries()) {
          const { bytes, scale } = quantize(vectors[index])
          insertChunk.run(
            doc.path,
            segment.start,
            segment.end,
            segment.text,
            bytes,
            scale
          )
        }
        db.exec("COMMIT")
      } catch (error) {
        db.exec("ROLLBACK")
        throw error
      }
      changed += 1
      indexedChunks += segments.length
    }
    const fileCount = db
      .prepare("SELECT COUNT(*) AS count FROM documents")
      .get().count
    const hits = []
    if (fileCount && snapshot.query?.trim()) {
      const [query] = await embed(directory, [
        `为这个句子生成表示以用于检索相关文章：${snapshot.query}`
      ])
      for (const row of db
        .prepare("SELECT path,start,end,text,vector,scale FROM chunks")
        .iterate()) {
        const vector = new Int8Array(
          row.vector.buffer,
          row.vector.byteOffset,
          row.vector.byteLength
        )
        if (vector.length !== query.length) continue
        let score = 0
        for (let index = 0; index < vector.length; index += 1)
          score += vector[index] * query[index]
        score *= row.scale
        if (score < 0.44 || (hits.length === 4 && score <= hits.at(-1).score))
          continue
        hits.push({
          path: row.path,
          startLine: row.start,
          endLine: row.end,
          text: row.text,
          score
        })
        hits.sort((a, b) => b.score - a.score)
        if (hits.length > 4) hits.pop()
      }
    }
    return {
      files: fileCount,
      changed,
      limited,
      evidence: hits.map(({ score, ...hit }) => hit)
    }
  } finally {
    db.close()
  }
}

export function workspaceIndex(storage, directory, snapshot) {
  // 多个索引请求共享模型和数据库，按顺序更新。
  const result = queue.then(() => indexAndSearch(storage, directory, snapshot))
  queue = result.catch(() => {})
  return result
}
