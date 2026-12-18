"""events.jsonl -> a readable transcript. Usage: transcript.py events.jsonl"""
import sys
import transcript_lib

print(transcript_lib.render(sys.argv[1]))
