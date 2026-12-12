#!/usr/bin/env python3
"""
Flowork App Backend Logic
"""
import sys
import json

def execute(payload):
    action = payload.get("action", "ping")
    if action == "ping":
        return {"status": "ok", "message": "Pong from Sovereign Backend"}
    return {"status": "error", "message": f"Unknown action: {action}"}

if __name__ == "__main__":
    if len(sys.argv) > 1:
        try:
            data = json.loads(sys.argv[1])
            res = execute(data)
            print(json.dumps(res))
        except Exception as e:
            print(json.dumps({"status": "error", "message": str(e)}))
