# Provider 模型获取实现说明

本文说明当前项目中 Provider 获取模型的实现方式。内容以当前源码为准，覆盖：

- Claude API Provider
- Codex API Provider
- Codex 官方账号
- Google 账号
- 模型获取后的保存与 Codex CLI 同步

本文描述的是模型目录发现流程。获取到模型名称或模型元数据，并不代表项目已经对每个模型执行了一次真实推理验证。

## 1. 总体调用链

普通 Provider 的模型获取从 Provider 编辑页发起，经过 Vue、Tauri IPC 和 Rust API，最后请求上游的模型列表接口。

```mermaid
sequenceDiagram
    participant User as Provider 编辑页
    participant Vue as providers/index.vue
    participant IPC as Tauri dispatch_api
    participant Rust as runtime_provider.rs
    participant Upstream as Provider 上游 /models
    participant Store as SQLite Provider 存储
    participant CLI as Codex CLI 配置目录

    User->>Vue: 点击“获取上游模型”
    Vue->>IPC: claude-models:fetch 或 codex-models:fetch
    IPC->>Rust: 读取 Provider、API Key、代理和请求地址
    Rust->>Upstream: GET /v1/models 或自定义 models 地址
    Upstream-->>Rust: data / models / JSON 数组
    Rust-->>Vue: 标准化后的模型列表
    Vue->>Vue: 更新编辑草稿
    Rust->>Store: Claude 已保存 Provider 立即缓存候选列表
    Vue->>IPC: 保存 Provider
    IPC->>Store: 保存 modelList、modelCatalog 和同步开关
    Rust->>CLI: Codex 启用同步时写入模型 catalog
```

前端 API 封装位于 [`src/api/modules/providers.js`](../src/api/modules/providers.js)，Tauri 请求统一经过 [`src/api/request.js`](../src/api/request.js) 的 `dispatch_api`。

## 2. 前端入口

### 2.1 Claude Provider

Claude 的获取入口是 [`src/features/providers/index.vue:3143`](../src/features/providers/index.vue#L3143) 的 `fetchClaudeModels()`。

请求参数来自当前编辑草稿：

```js
{
  providerId: draft.id || undefined,
  baseUrl: draft.baseUrl,
  proxy: draft.proxy,
  authField: draft.authField,
  keyId: activeDraftApiKey.value?.masked
    ? draft.activeApiKeyId
    : undefined,
  apiKey: activeDraftApiKey.value?.apiKey || draft.apiKey
}
```

前端调用：

```js
providerApi.fetchClaudeModels(payload)
```

返回结果中的 `catalog.models` 是字符串数组，前端会使用换行符写回 `modelDrafts.modelList`。如果编辑的是已有 Provider，后端会同时缓存候选模型列表；如果是新建 Provider，列表会随着后续保存动作一起持久化。

请求带有序号和配置一致性检查。如果用户在请求返回前切换了 Provider、修改了地址、代理、认证字段或 API Key，迟到的结果不会覆盖当前编辑内容。

### 2.2 Codex Provider

Codex 的获取入口是 [`src/features/providers/index.vue:3185`](../src/features/providers/index.vue#L3185) 的 `fetchCodexModels()`。

请求参数与 Claude 类似，但普通 Codex Provider 不传 `authField`：

```js
{
  providerId: draft.id || undefined,
  baseUrl: draft.baseUrl,
  proxy: draft.proxy,
  keyId: activeDraftApiKey.value?.masked
    ? draft.activeApiKeyId
    : undefined,
  apiKey: activeDraftApiKey.value?.apiKey || draft.apiKey
}
```

Codex 返回完整模型 catalog 后，前端会：

1. 将 `catalog.models[].slug` 写入模型列表编辑框。
2. 选择第一个 `visibility` 不为 `hide` 的模型作为主模型。
3. 如果所有模型都隐藏，则使用返回列表中的第一个模型。
4. 将完整 catalog 保存在 `codexModelCatalog` 编辑状态中。
5. 等待用户保存 Provider，并根据“同步模型列表”选项决定是否应用到 Codex CLI。

获取 Codex 模型本身不会自动开启模型同步。

## 3. Tauri IPC 分发

Provider API 的前端封装如下：

```js
fetchClaudeModels: payload => request("claude-models:fetch", payload)
fetchCodexModels: payload => request("codex-models:fetch", payload)
syncCodexModels: payload => request("codex-models:sync", payload)
```

后端分发位于 [`src-tauri/src/core/state.rs:1719`](../src-tauri/src/core/state.rs#L1719)：

| IPC channel | Rust 处理函数 | 作用 |
| --- | --- | --- |
| `claude-models:fetch` | `runtime_provider::fetch_claude_models` | 获取并处理 Claude 模型列表 |
| `codex-models:fetch` | `runtime_provider::fetch_codex_models` | 获取并标准化 Codex 模型 catalog |
| `codex-models:sync` | `runtime_provider::sync_codex_provider_models` | 保存 Codex Provider 的模型设置并同步当前 CLI 配置 |

Claude 获取完成后会刷新应用状态并发送状态变更事件。Codex 获取只返回 catalog；Codex 的保存和同步在后续 Provider 保存或显式同步阶段处理。

## 4. 普通 Provider 的 Rust 请求流程

Claude 和普通 Codex API Provider 都复用 [`src-tauri/src/api/runtime_provider.rs:275`](../src-tauri/src/api/runtime_provider.rs#L275) 的 `fetch_provider_model_catalog()`。

### 4.1 Provider 和密钥解析顺序

当请求中存在 `providerId` 时，后端会读取本地已保存 Provider，用于补充配置和读取密钥。

请求地址的优先级：

1. 本次请求传入的 `baseUrl`。
2. 已保存 Provider 的 `baseUrl`。
3. 只有 Claude 在前两项都为空时才使用 `https://api.anthropic.com`。

API Key 的优先级：

1. 本次请求传入且非空的 `apiKey`。
2. 本次请求传入的 `keyId` 对应的已保存密钥。
3. Provider 当前激活的密钥。

页面显示的脱敏密钥不会直接作为真实认证值发送。前端会传 `keyId`，由 Rust 后端从本地密钥存储中读取完整值。

Provider 保存的自定义 headers 也会由后端附加到请求中。当前编辑页只把地址、代理、认证字段和密钥传给获取接口，因此尚未保存的自定义 headers 不属于这次模型获取请求。

### 4.2 请求客户端和代理

后端使用 `reqwest::Client` 创建 HTTP 客户端：

- 禁止自动跟随重定向。
- 如果配置了 `proxy`，使用 `reqwest::Proxy::all()` 设置代理。
- 请求使用 `Accept: application/json`。
- 当前函数没有额外设置手动超时时间，网络错误直接返回给调用方。

### 4.3 模型 URL 生成规则

URL 生成位于 [`src-tauri/src/api/codex_models.rs:113`](../src-tauri/src/api/codex_models.rs#L113) 的 `models_url()`。

只接受带 host 的 `http` 或 `https` 地址。对于没有明确模型路径的地址，系统会补充 `/models`：

| Provider 配置的 `baseUrl` | 实际请求地址 |
| --- | --- |
| `https://example.com` | `https://example.com/v1/models` |
| `https://example.com/v1` | `https://example.com/v1/models` |
| `https://example.com/v1/messages` | `https://example.com/v1/models` |
| `https://example.com/v1/chat/completions` | `https://example.com/v1/models` |
| `https://example.com/v1/responses` | `https://example.com/v1/models` |
| `https://example.com/custom/models` | 保持原地址 |
| `https://example.com/models.json` | 保持原地址 |

请求地址必须是完整的 HTTP/HTTPS URL。`file://`、本地路径或没有 host 的地址会直接报错。

### 4.4 认证头

认证逻辑位于 [`src-tauri/src/api/runtime_provider.rs:321`](../src-tauri/src/api/runtime_provider.rs#L321) 附近：

| 场景 | 请求头 |
| --- | --- |
| Claude 且 `authField == "ANTHROPIC_API_KEY"` | `x-api-key: <API Key>` |
| Claude 的其他认证字段 | `Authorization: Bearer <API Key>` |
| 普通 Codex API Provider | `Authorization: Bearer <API Key>` |

Claude 请求额外发送：

```http
anthropic-version: 2023-06-01
```

一个普通 Codex API Provider 的典型请求类似：

```http
GET https://provider.example.com/v1/models
Accept: application/json
Authorization: Bearer <API_KEY>
```

一个使用 Claude API Key 认证的请求类似：

```http
GET https://api.anthropic.com/v1/models
Accept: application/json
anthropic-version: 2023-06-01
x-api-key: <API_KEY>
```

## 5. Claude 模型处理

Claude 处理入口是 [`src-tauri/src/api/runtime_provider.rs:241`](../src-tauri/src/api/runtime_provider.rs#L241) 的 `fetch_claude_models()`。

### 5.1 支持的响应格式

共享请求函数可以从以下位置读取模型数组：

```json
{
  "data": [
    { "id": "claude-sonnet-example" }
  ]
}
```

```json
{
  "models": [
    { "id": "claude-sonnet-example" }
  ]
}
```

或者直接返回数组：

```json
[
  { "id": "claude-sonnet-example" },
  { "id": "claude-haiku-example" }
]
```

模型名称按以下顺序读取：

1. 对象的 `id`。
2. 对象的 `slug`。
3. 对象自身是字符串时使用该字符串。

之后会清理空值，并按 ASCII 大小写不敏感去重，同时保留上游返回顺序。

### 5.2 分页

Claude 支持基于游标的分页。当响应包含：

```json
{
  "has_more": true,
  "last_id": "last-model-id"
}
```

后端会继续请求：

```text
<models-url>?after_id=last-model-id
```

分页过程会记录已经使用过的游标，防止空游标或重复游标造成死循环。只有全部页面成功获取后，才会合并模型列表并返回。

如果 HTTP 请求失败、JSON 解析失败、响应格式不正确、游标无效或最终列表为空，已有的 Claude 模型候选列表不会被覆盖。

### 5.3 保存行为

已有 Provider 获取成功后，Rust 会只更新：

```json
{
  "runtimeConfig": {
    "modelList": [
      "claude-sonnet-example",
      "claude-haiku-example"
    ]
  }
}
```

它不会覆盖当前的 `mainModel`、`haikuModel`、`sonnetModel`、`opusModel` 或密钥配置。

新建 Provider 没有 `providerId` 时，获取结果只进入当前编辑草稿；点击保存后，前端将模型列表作为 Provider 的 `runtimeConfig.modelList` 一起提交。

## 6. Codex API Provider 模型处理

Codex API Provider 入口是 [`src-tauri/src/api/runtime_provider.rs:223`](../src-tauri/src/api/runtime_provider.rs#L223) 的 `fetch_codex_models()`。

对于普通 API Provider，它会先调用共享请求函数，再调用 [`src-tauri/src/api/codex_models.rs:7`](../src-tauri/src/api/codex_models.rs#L7) 的 `normalize_catalog()`。

### 6.1 支持的响应格式

Codex 标准化支持：

```json
{
  "models": [
    {
      "slug": "custom-model",
      "display_name": "Custom Model",
      "context_window": 128000
    }
  ]
}
```

也支持 `data` 字段或顶层数组。

模型标识按以下顺序读取：

1. `slug`
2. `id`
3. 字符串模型名

同名模型按大小写不敏感规则去重。

### 6.2 catalog 标准化

Codex CLI 使用的不只是模型名称，因此标准化函数会为每个模型补齐或保留以下字段：

- `slug`
- `display_name`
- `description`
- `default_reasoning_level`
- `supported_reasoning_levels`
- `context_window`
- `auto_compact_token_limit`
- `input_modalities`
- `supported_in_api`
- `visibility`
- `parallel_tool_calls`
- 其他上游返回的 metadata

如果上游返回同名字段，标准化逻辑会保留上游值，并对关键字段进行必要的兜底修正。

以下模型会被标记为隐藏：

- `gpt-image` 开头的模型
- `dall-e` 开头的模型
- 名称包含 `auto-review` 的模型
- 上游已经标记为 `visibility: "hide"` 的模型

本地补全的上下文窗口、推理档位和压缩阈值是 CLI catalog 的兼容默认值，不是对上游真实能力的探测结果。

### 6.3 保存和同步

Provider 保存时，前端提交：

```json
{
  "runtimeConfig": {
    "mainModel": "custom-model",
    "modelList": "custom-model\nanother-model",
    "modelCatalog": {
      "models": []
    },
    "syncModelList": true
  }
}
```

保存逻辑位于 [`src/features/providers/index.vue:4803`](../src/features/providers/index.vue#L4803)。

`syncModelList` 的含义是是否将该 Provider 的模型列表应用到 Codex CLI：

- `false`：模型列表仍可以保存在 Provider 配置中，但不覆盖 Codex 当前的自定义模型 catalog。
- `true` 且模型列表非空：Provider 生效时可同步到 Codex CLI。
- 取消同步、停用 Provider、切换到官方账号或使用空列表时，会移除自定义 catalog 覆盖，让 Codex 使用自身默认列表。

同步入口为 `codex-models:sync`，后端实现位于 [`src-tauri/src/api/runtime_provider.rs:3265`](../src-tauri/src/api/runtime_provider.rs#L3265)。

当 Provider 满足同步条件时，系统会在 Codex 配置目录写入：

```text
.monkey_thief_model_catalog.json
```

写入逻辑位于 [`src-tauri/src/api/runtime_provider.rs:3241`](../src-tauri/src/api/runtime_provider.rs#L3241)。生成的 Codex 配置会引用：

```toml
model_catalog_json = ".monkey_thief_model_catalog.json"
```

## 7. Codex 官方账号

如果 `fetch_codex_models()` 收到 `accountId`，它不会走普通 Provider 的 `baseUrl` 和 API Key，而是进入 [`src-tauri/src/api/codex_account.rs:448`](../src-tauri/src/api/codex_account.rs#L448) 的官方账号模型获取流程。

流程如下：

1. 准备或刷新当前 Codex 账号。
2. 从 Codex 配置目录的 `models_cache.json` 读取 `client_version`。
3. 如果没有缓存版本，使用 `0.153.4` 作为默认版本。
4. 请求：

   ```text
   https://chatgpt.com/backend-api/codex/models?client_version=<version>
   ```

5. 使用账号访问令牌进行 Bearer 认证。
6. 附加 `Chatgpt-Account-Id`、`Originator`、User-Agent 和 `Accept` 请求头。
7. 对返回结果复用 `normalize_catalog()`。

官方账号的模型来源由 ChatGPT/Codex 服务决定，Provider 编辑页的普通 `baseUrl` 不参与此路径。

## 8. Google 账号

Google 账号使用自己的刷新流程，不复用普通 Provider 的 `/models` 请求。

实现位于 [`src-tauri/src/api/google_account.rs:367`](../src-tauri/src/api/google_account.rs#L367)：

1. 调用 `loadCodeAssist` 获取 Cloud Code 项目。
2. 根据项目调用 `fetchAvailableModels`。
3. 调用额度接口获取可用额度信息。
4. 将模型能力、额度和状态整理后写入账号 metadata。
5. 如果没有主模型，优先选择推荐模型，否则选择返回结果中的第一个模型。
6. 将模型写入当前 Google 账号对应的 Provider 模型记录。

Google Provider 由专用授权和本地网关流程维护，通用 Provider 保存接口不会覆盖其授权信息。

## 9. 错误和旧列表保护

模型获取失败时，错误主要来自以下几类：

- Provider 地址不是有效的 HTTP/HTTPS URL。
- 无法建立 HTTP 客户端或代理地址无效。
- 网络请求失败。
- 上游返回非 2xx 状态码。
- 响应不是可识别的 JSON 模型列表。
- 模型列表为空。
- Claude 分页游标为空或重复。
- 官方账号或 Google 账号需要重新授权。

Claude 和 Codex 标准化流程在发现空结果时都会返回错误，避免用空列表替换旧配置。Claude 的分页逻辑还会等所有页面成功后才更新已有 Provider。

## 10. 当前实现的边界

当前普通 Provider 模型发现是一个兼容接口实现，要求上游满足以下条件：

1. 提供可访问的 HTTP/HTTPS 模型列表地址。
2. 能接受项目生成的认证头，或通过 Provider 自定义 headers 兼容认证。
3. 返回 `models`、`data` 或顶层 JSON 数组。
4. 模型项至少能够提供 `id`、`slug` 或字符串名称。

因此，模型获取功能本身不会自动识别任意厂商的私有模型发现协议，也不会通过网页抓取模型列表。对于不兼容 `/models` 的服务，需要在 Provider 中填写该服务可用的自定义模型 JSON 地址，或扩展后端的模型发现适配器。

## 11. 相关源码索引

| 文件 | 关键内容 |
| --- | --- |
| [`src/features/providers/index.vue`](../src/features/providers/index.vue) | Provider 编辑页、获取按钮、草稿更新和保存 payload |
| [`src/features/providers/components/ProviderModelListEditor.vue`](../src/features/providers/components/ProviderModelListEditor.vue) | Codex 模型列表编辑器和同步开关 |
| [`src/api/modules/providers.js`](../src/api/modules/providers.js) | 前端 Provider API channel |
| [`src/api/request.js`](../src/api/request.js) | Tauri IPC 请求封装 |
| [`src-tauri/src/core/state.rs`](../src-tauri/src/core/state.rs) | `claude-models:fetch`、`codex-models:fetch`、`codex-models:sync` 分发 |
| [`src-tauri/src/api/runtime_provider.rs`](../src-tauri/src/api/runtime_provider.rs) | 普通 Provider 请求、Claude 处理、Codex 保存和同步 |
| [`src-tauri/src/api/codex_models.rs`](../src-tauri/src/api/codex_models.rs) | URL 生成、Codex catalog 标准化和原子写入 |
| [`src-tauri/src/api/codex_account.rs`](../src-tauri/src/api/codex_account.rs) | Codex 官方账号模型获取 |
| [`src-tauri/src/api/google_account.rs`](../src-tauri/src/api/google_account.rs) | Google 账号模型和额度刷新 |

