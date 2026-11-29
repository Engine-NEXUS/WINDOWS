import json, statistics, subprocess, time

Q = ["What is the capital of Australia?", "How tall is the Eiffel Tower?",
     "Explain what a mutex is in one sentence.", "Is 91 a prime number?",
     "Who wrote Pride and Prejudice?", "What is a good name for a pet goldfish?"]
SYS = "You are NEXUS, a concise voice assistant. Answer in 1-3 sentences. No markdown."


def call(model, q, effort, max_tokens):
    body = {"model": model, "messages": [{"role": "system", "content": SYS}, {"role": "user", "content": q}],
            "max_tokens": max_tokens, "temperature": 0.3}
    if effort:
        body["reasoning_effort"] = effort
    t = time.time()
    out = subprocess.run(["curl", "-s", "-m", "40", "https://api.groq.com/openai/v1/chat/completions",
                          "-H", "Authorization: Bearer placeholder", "-H", "Content-Type: application/json",
                          "-d", json.dumps(body)], capture_output=True, text=True).stdout
    dt = time.time() - t
    try:
        j = json.loads(out)
        m = j["choices"][0]["message"]
        return dt, (m.get("content") or "").strip(), j["usage"]["completion_tokens"], j["choices"][0]["finish_reason"]
    except Exception:
        return dt, "", 0, "error:" + out[:80]


for model in ["openai/gpt-oss-120b", "openai/gpt-oss-20b"]:
    for label, effort, mt in [("default(500)", None, 500), ("low(300)", "low", 300)]:
        ts, toks, empty, trunc = [], [], 0, 0
        for q in Q:
            dt, text, ct, fin = call(model, q, effort, mt)
            ts.append(dt)
            toks.append(ct)
            empty += (text == "")
            trunc += (fin == "length")
        print(f"{model:22} {label:13} median {statistics.median(ts)*1000:5.0f} ms  mean {statistics.mean(ts)*1000:5.0f} ms  "
              f"completion tokens/q {statistics.mean(toks):5.1f}  empty {empty}/{len(Q)}  truncated {trunc}/{len(Q)}")
