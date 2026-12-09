// 根据 screenshot-win 的候选矩形算法说明实现，使用原图物理像素。
// 算法参考：uclogic/screenshot-win，8cef278c4042827a82ecd088b456eae791c69af3。
// 对应 selector/candidates.go 和 selector/candidate_lines.go 的边缘、线段与四边组合流程。
function candidateEdges(gray, width, height) {
  const size = width * height
  const blur = new Uint8Array(size)
  for (let y = 1; y < height - 1; y += 1) {
    for (let x = 1; x < width - 1; x += 1) {
      const index = y * width + x
      blur[index] =
        (gray[index - width - 1] +
          2 * gray[index - width] +
          gray[index - width + 1] +
          2 * gray[index - 1] +
          4 * gray[index] +
          2 * gray[index + 1] +
          gray[index + width - 1] +
          2 * gray[index + width] +
          gray[index + width + 1]) >>
        4
    }
  }

  const magnitude = new Uint16Array(size)
  const direction = new Uint8Array(size)
  for (let y = 2; y < height - 2; y += 1) {
    for (let x = 2; x < width - 2; x += 1) {
      const index = y * width + x
      const gx =
        -blur[index - width - 1] +
        blur[index - width + 1] -
        2 * blur[index - 1] +
        2 * blur[index + 1] -
        blur[index + width - 1] +
        blur[index + width + 1]
      const gy =
        -blur[index - width - 1] -
        2 * blur[index - width] -
        blur[index - width + 1] +
        blur[index + width - 1] +
        2 * blur[index + width] +
        blur[index + width + 1]
      const ax = Math.abs(gx)
      const ay = Math.abs(gy)
      magnitude[index] = ax + ay
      if (ay * 1000 <= ax * 414) direction[index] = 0
      else if (ax * 1000 <= ay * 414) direction[index] = 2
      else direction[index] = gx * gy > 0 ? 1 : 3
    }
  }

  const edges = new Uint8Array(size)
  for (let y = 2; y < height - 2; y += 1) {
    for (let x = 2; x < width - 2; x += 1) {
      const index = y * width + x
      if (direction[index] !== 0 && direction[index] !== 2) continue
      const step = direction[index] === 2 ? width : 1
      const bit = direction[index] === 2 ? 2 : 1
      if (
        magnitude[index] >= 20 &&
        magnitude[index] >= magnitude[index - step] &&
        magnitude[index] >= magnitude[index + step]
      ) {
        edges[index] = bit
        if (magnitude[index] >= 100) edges[index] |= bit << 2
      }
    }
  }
  return edges
}

function cannyEdges(gray, width, height) {
  // 灰度图按复制边界计算 Sobel，幅值和轮廓掩码各留一圈零。
  const stride = width + 2
  const length = stride * (height + 2)
  const magnitudes = new Uint16Array(length)
  const directions = new Uint8Array(length)
  for (let y = 0; y < height; y += 1) {
    const row = y * width
    const above = y === 0 ? row : row - width
    const below = y === height - 1 ? row : row + width
    let index = (y + 1) * stride + 1
    for (let x = 0; x < width; x += 1, index += 1) {
      const left = x === 0 ? x : x - 1
      const right = x === width - 1 ? x : x + 1
      const dx =
        gray[above + right] +
        2 * gray[row + right] +
        gray[below + right] -
        gray[above + left] -
        2 * gray[row + left] -
        gray[below + left]
      const dy =
        gray[below + left] +
        2 * gray[below + x] +
        gray[below + right] -
        gray[above + left] -
        2 * gray[above + x] -
        gray[above + right]
      const ax = Math.abs(dx)
      const ay = Math.abs(dy)
      const magnitude = ax + ay
      magnitudes[index] = magnitude
      if (magnitude <= 20) continue
      const slope = ay << 15
      const shallow = ax * 13573
      directions[index] =
        slope < shallow
          ? 0
          : slope > shallow + (ax << 16)
            ? 1
            : (dx ^ dy) < 0
              ? 2
              : 3
    }
  }

  const edges = new Uint8Array(length)
  const steps = [1, stride, stride - 1, stride + 1]
  let weakCount = 0
  for (let index = stride + 1; index < length - stride - 1; index += 1) {
    const magnitude = magnitudes[index]
    if (magnitude <= 20) continue
    const direction = directions[index]
    const step = steps[direction]
    const next = magnitudes[index + step]
    if (
      magnitude <= magnitudes[index - step] ||
      magnitude < next ||
      (direction >= 2 && magnitude === next)
    )
      continue
    if (magnitude > 60) edges[index] = 1
    else {
      edges[index] = 2
      weakCount += 1
    }
  }

  // 只保留能沿八邻域连到强边的弱边，弱边入栈时即标记为已访问。
  if (weakCount) {
    const neighbors = [
      -stride - 1,
      -stride,
      -stride + 1,
      -1,
      1,
      stride - 1,
      stride,
      stride + 1
    ]
    const stack = []
    for (
      let index = stride + 1;
      index < length - stride - 1 && weakCount;
      index += 1
    ) {
      if (edges[index] !== 1) continue
      stack.push(index)
      while (stack.length) {
        const current = stack.pop()
        for (const offset of neighbors) {
          const neighbor = current + offset
          if (edges[neighbor] !== 2) continue
          edges[neighbor] = 1
          weakCount -= 1
          stack.push(neighbor)
        }
      }
    }
    if (weakCount) {
      for (let index = stride + 1; index < length - stride - 1; index += 1) {
        if (edges[index] === 2) edges[index] = 0
      }
    }
  }

  // 只连接两端都有边缘的单像素断点，且只读原掩码，避免连续填补真实缺口。
  // 非极大值抑制结束后复用方向缓冲区保存结果。
  directions.set(edges)
  for (let y = 1; y <= height; y += 1) {
    let index = y * stride + 1
    for (let x = 0; x < width; x += 1, index += 1) {
      if (
        edges[index] === 0 &&
        (edges[index - 1] & edges[index + 1] ||
          edges[index - stride] & edges[index + stride] ||
          edges[index - stride - 1] & edges[index + stride + 1] ||
          edges[index - stride + 1] & edges[index + stride - 1])
      )
        directions[index] = 1
    }
  }
  return directions
}

function outlineRectangles(gray, width, height) {
  const edges = cannyEdges(gray, width, height)
  const stride = width + 2
  const dx = [1, 1, 0, -1, -1, -1, 0, 1]
  const dy = [0, -1, -1, -1, 0, 1, 1, 1]
  const offsets = dx.map((step, index) => step + dy[index] * stride)
  const rectangles = []

  // 同时跟踪外轮廓和孔洞轮廓，沿轮廓累计面积与外接框，省去存储顶点。
  for (let y = 0; y < height; y += 1) {
    let index = (y + 1) * stride + 1
    let previous = 0
    for (let x = 0; x < width; x += 1, index += 1) {
      const pixel = edges[index]
      const outer = previous === 0 && pixel === 1
      const hole = pixel === 0 && (previous === 1 || previous === 2)
      if (!outer && !hole) {
        previous = pixel
        continue
      }

      const start = hole ? index - 1 : index
      const initialDirection = hole ? 0 : 4
      let direction = initialDirection
      let first
      do {
        direction = (direction + 7) & 7
        first = start + offsets[direction]
      } while (edges[first] === 0 && direction !== initialDirection)
      if (direction === initialDirection) {
        edges[start] = 0x82
        previous = edges[index]
        continue
      }

      let current = start
      let px = hole ? x - 1 : x
      let py = y
      let left = px
      let right = px
      let top = py
      let bottom = py
      let doubleArea = 0
      while (true) {
        const searchStart = direction
        let next
        do {
          direction = (direction + 1) & 7
          next = current + offsets[direction]
        } while (edges[next] === 0)
        // 右侧标记可区分已访问边界与仍需追踪的孔洞起点。
        if (direction > 0 && direction - 1 < searchStart) edges[current] = 0x82
        else if (edges[current] === 1) edges[current] = 2
        doubleArea += px * dy[direction] - py * dx[direction]
        px += dx[direction]
        py += dy[direction]
        left = Math.min(left, px)
        right = Math.max(right, px)
        top = Math.min(top, py)
        bottom = Math.max(bottom, py)
        if (next === start && current === first) break
        current = next
        direction = (direction + 4) & 7
      }
      const w = right - left + 1
      const h = bottom - top + 1
      if (
        h >= 20 &&
        h <= height * 0.15 &&
        w >= 50 &&
        w <= width * 0.6 &&
        w > 1.5 * h &&
        w < 15 * h &&
        Math.abs(doubleArea) * 100 >= 2 * w * h * 88
      ) {
        rectangles.push({ x: left, y: top, width: w, height: h })
      }
      previous = edges[index]
    }
  }
  return rectangles
}

function candidateLines(edges, width, height, vertical) {
  const across = vertical ? width : height
  const along = vertical ? height : width
  const bit = vertical ? 1 : 2
  const minimum = vertical ? 56 : 76
  const stride = vertical ? 1 : width
  const segments = []

  for (let position = 2; position < across - 2; position += 1) {
    let start = -1
    let last = -1
    const flush = () => {
      if (start < 0 || last - start + 1 < minimum) return
      for (let index = segments.length - 1; index >= 0; index -= 1) {
        const segment = segments[index]
        if (position - segment.lo > 12) break
        if (
          position - segment.hi <= 4 &&
          Math.abs(start - segment.start) <= 8 &&
          Math.abs(last - segment.end) <= 8
        ) {
          segment.hi = position
          segment.start = Math.min(segment.start, start)
          segment.end = Math.max(segment.end, last)
          return
        }
      }
      segments.push({ lo: position, hi: position, start, end: last })
    }
    // 固定宽度的边缘带每次读取五个采样，贴近图像边界时重复最外侧的有效采样。
    const farBefore = -Math.min(2, position - 2) * stride
    const nearBefore = position > 2 ? -stride : 0
    const nearAfter = position < across - 3 ? stride : 0
    const farAfter = Math.min(2, across - 3 - position) * stride
    for (let offset = 2; offset < along - 2; offset += 1) {
      const index = vertical
        ? offset * width + position
        : position * width + offset
      const value =
        edges[index + farBefore] |
        edges[index + nearBefore] |
        edges[index] |
        edges[index + nearAfter] |
        edges[index + farAfter]
      if (value & bit) {
        if (start < 0) start = offset
        last = offset
      } else if (start >= 0 && offset - last > 8) {
        flush()
        start = -1
      }
    }
    flush()
  }

  // 合并厚边和相邻轨迹后再统计覆盖率，前缀和用于后续四边组合。
  const lines = segments.map((segment) => {
    const hits = new Uint32Array(segment.end - segment.start + 2)
    const strong = new Uint32Array(hits.length)
    const breaks = []
    let gap = 0
    for (let offset = segment.start; offset <= segment.end; offset += 1) {
      let value = 0
      let index = vertical
        ? offset * width + segment.lo
        : segment.lo * width + offset
      for (
        let scan = segment.lo;
        scan <= segment.hi;
        scan += 1, index += stride
      ) {
        value |= edges[index]
      }
      const current = offset - segment.start
      hits[current + 1] = hits[current]
      strong[current + 1] = strong[current]
      if (value & bit) {
        hits[current + 1] += 1
        gap = 0
      } else {
        gap += 1
        if (gap > 8) breaks.push(offset)
      }
      if (value & (bit << 2)) strong[current + 1] += 1
    }
    return {
      position: Math.floor((segment.lo + segment.hi) / 2),
      start: segment.start,
      end: segment.end,
      hits,
      strong,
      breaks
    }
  })
  return lines.sort(
    (left, right) => left.position - right.position || left.start - right.start
  )
}

function supports(line, start, end) {
  if (start < line.start - 12 || end > line.end + 12) return false
  const first = start + 12
  const last = end - 12
  if (first > last || first < line.start || last > line.end) return false
  const lo = first - line.start
  const hi = last - line.start + 1
  const length = hi - lo
  const coverage =
    (line.strong[hi] - line.strong[lo]) * 100 < length * 25 ? 85 : 75
  if ((line.hits[hi] - line.hits[lo]) * 100 < length * coverage) return false
  let left = 0
  let right = line.breaks.length
  while (left < right) {
    const middle = (left + right) >>> 1
    if (line.breaks[middle] < first + 8) left = middle + 1
    else right = middle
  }
  return left === line.breaks.length || line.breaks[left] > last
}

function compareRectangles(left, right) {
  return (
    left.width * left.height - right.width * right.height ||
    left.y - right.y ||
    left.x - right.x ||
    left.y + left.height - right.y - right.height ||
    left.x + left.width - right.x - right.width
  )
}

function uniqueRectangles(lines, outlines) {
  // 大框保留直线定位结果；同一小控件有内外轮廓时优先覆盖外沿。
  const rectangles = [
    ...lines.sort(compareRectangles),
    ...outlines.sort((left, right) => compareRectangles(right, left))
  ]
  const result = []
  const buckets = new Map()
  for (const rectangle of rectangles) {
    const right = rectangle.x + rectangle.width
    const bottom = rectangle.y + rectangle.height
    let duplicate = false
    // 仅合并四条边都接近的框，保留相互包裹的不同矩形。
    search: for (
      let x0 = Math.floor((rectangle.x - 3) / 4);
      x0 <= Math.floor((rectangle.x + 3) / 4);
      x0 += 1
    ) {
      for (
        let y0 = Math.floor((rectangle.y - 3) / 4);
        y0 <= Math.floor((rectangle.y + 3) / 4);
        y0 += 1
      ) {
        for (
          let x1 = Math.floor((right - 3) / 4);
          x1 <= Math.floor((right + 3) / 4);
          x1 += 1
        ) {
          for (
            let y1 = Math.floor((bottom - 3) / 4);
            y1 <= Math.floor((bottom + 3) / 4);
            y1 += 1
          ) {
            const nearby = buckets.get(`${x0},${y0},${x1},${y1}`)
            if (!nearby) continue
            for (const old of nearby) {
              if (
                Math.abs(rectangle.x - old.x) <= 3 &&
                Math.abs(rectangle.y - old.y) <= 3 &&
                Math.abs(right - old.x - old.width) <= 3 &&
                Math.abs(bottom - old.y - old.height) <= 3
              ) {
                duplicate = true
                break search
              }
            }
          }
        }
      }
    }
    if (duplicate) continue
    result.push(rectangle)
    const key = `${Math.floor(rectangle.x / 4)},${Math.floor(rectangle.y / 4)},${Math.floor(right / 4)},${Math.floor(bottom / 4)}`
    const bucket = buckets.get(key)
    if (bucket) bucket.push(rectangle)
    else buckets.set(key, [rectangle])
  }
  return result.sort(compareRectangles)
}

function lineRectangles(gray, width, height) {
  const edges = candidateEdges(gray, width, height)
  const horizontal = candidateLines(edges, width, height, false)
  const vertical = candidateLines(edges, width, height, true)
  const rectangles = []
  for (let topIndex = 0; topIndex < horizontal.length; topIndex += 1) {
    const top = horizontal[topIndex]
    for (
      let bottomIndex = topIndex + 1;
      bottomIndex < horizontal.length;
      bottomIndex += 1
    ) {
      const bottom = horizontal[bottomIndex]
      if (bottom.position - top.position + 1 < 80) continue
      const lo = Math.max(top.start, bottom.start) - 12
      const hi = Math.min(top.end, bottom.end) + 12
      if (hi - lo + 1 < 100) continue
      let first = 0
      let last = vertical.length
      while (first < last) {
        const middle = (first + last) >>> 1
        if (vertical[middle].position < lo) first = middle + 1
        else last = middle
      }
      const sides = []
      for (
        let index = first;
        index < vertical.length && vertical[index].position <= hi;
        index += 1
      ) {
        if (supports(vertical[index], top.position, bottom.position))
          sides.push(vertical[index])
      }
      for (let leftIndex = 0; leftIndex < sides.length; leftIndex += 1) {
        const left = sides[leftIndex].position
        for (
          let rightIndex = leftIndex + 1;
          rightIndex < sides.length;
          rightIndex += 1
        ) {
          const right = sides[rightIndex].position
          if (
            right - left + 1 < 100 ||
            !supports(top, left, right) ||
            !supports(bottom, left, right)
          )
            continue
          rectangles.push({
            x: left,
            y: top.position,
            width: right - left + 1,
            height: bottom.position - top.position + 1
          })
        }
      }
    }
  }
  return rectangles
}

export function detectRectangles(pixels, width, height) {
  const size = width * height
  if (
    !Number.isInteger(width) ||
    !Number.isInteger(height) ||
    width <= 0 ||
    height <= 0 ||
    pixels.length !== size * 4
  )
    throw new Error("矩形检测像素数据不完整")
  if (size > 100_000_000) throw new Error("截图像素超过矩形检测上限")
  const hasLines = width >= 100 && height >= 80
  const hasOutlines = width * 0.6 >= 50 && height * 0.15 >= 20
  if (!hasLines && !hasOutlines) return []
  // 两套算法共用原图灰度，不缩图，也不修改 Worker 接收的 RGBA 像素。
  const gray = new Uint8Array(size)
  for (let index = 0, pixel = 0; index < size; index += 1, pixel += 4) {
    gray[index] =
      (9798 * pixels[pixel] +
        19235 * pixels[pixel + 1] +
        3735 * pixels[pixel + 2] +
        16384) >>
      15
  }
  const lines = hasLines ? lineRectangles(gray, width, height) : []
  const outlines = hasOutlines ? outlineRectangles(gray, width, height) : []
  return uniqueRectangles(lines, outlines)
}
