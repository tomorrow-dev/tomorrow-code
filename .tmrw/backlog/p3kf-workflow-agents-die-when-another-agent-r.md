---
id: p3kf
title: "Workflow agents die when another agent runs pkill -f on a word of their prompt"
status: done
milestone: "0.2.0"
rank: zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzznm
---
On the VPS (brained, ol55, 2026-12-13 14:17 and 14:25 UTC) three step sessions died with 'the agent gave no result: EOF while parsing': a sibling agent ran pkill -f 'vite --port 5199' seconds before each death. The workflow starts each agent() as tmrw -p with its whole prompt (task, diff, lessons) on the command line, so pkill -f matches every phase whose prompt quotes the command. The prompt must not be on the command line of the child: pass it on stdin, as the guardian already does for the arguments of a worker.