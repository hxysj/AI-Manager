import { request } from "../request"

export const inputShareApi = (payload) => request("input-share:action", payload)
