---
applyTo: "**"
---

# Agent Instructions

- Check the file current state before making changes. The user may already have modified it.
- Write type hints for all functions and methods possible, if you are dealing with a language that can accept type annotation (no need to write redundant types for most variables).
- Avoid excessive error handlings. Make it simple. Let it unwrap or fail properly.
-  Do not do backward compatibility work unless the current task explicitly requires a temporary comparison path.
-  Don't hide away from the problem. For example, if an error or warning happens, then don't disable the log, or disable my function
- **NO ANY TYPE OF HASHING (LIKE SHA256 and others) TO VERIFY THE COMPLETENESS OR VERSION**. DO NOT BE TOO DEFENSIVE. IF THERE IS A PROBLEM, FIX IT OR TELL ME.
- REMOVE THE OUTDATED TEST FOLDERS. IF YOU USE _r... TO FIX THE VERSION, ONLY LEAVE THE LATEST ONE. DO NOT LEAVE MULTIPLE VERSIONS.
    - Unless the old one is required by me or is very important
- I'm using voice input so the things may look a little strange.

Don't add any fallback logic or be over complicated. If something (target/specific requirements) are not clear, just stop and ask me. If something can't be done according to my plan, then stop and tell me, don't use a fallback logic I don't know.
