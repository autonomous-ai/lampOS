# What we learned from the ROS 2 Jazzy beginner guides

Research and adaptation: 2 December 2026, for #9436. The canonical docs site
returned an Anubis access-denied page in this environment. The research used the
corresponding ROS-hosted `repo.test.ros2.org/en/jazzy/` pages and cross-checked the
[Jazzy documentation source](https://github.com/ros2/ros2_documentation/tree/jazzy/source/Tutorials).
No ROS installation or robot experiment is claimed.

## Five lessons applied here

1. **Look before code.** [Turtlesim and rqt][turtle] make the first system visible.
   Page 1 opens Mirror before installing Python. Its connection label and topic
   list give a starting observation; a camera gap is not silently called success.
2. **Do, then see.** [Topics][topics] couples an operation with its data, while
   [services][services] shows a response. Each lamp page contains a runnable
   file and an expected output. Dynamic counts are marked, and model replies are
   distinguished from deterministic fake fixtures. Delivery and physical completion
   are not interchangeable.
3. **Repeat one page shape.** The [nodes][nodes] page has a goal, time estimate,
   background, prerequisites, tasks, summary and next steps. Our pages keep that
   rhythm, with “Before you start” and a single next lesson. Learners do not need
   to discover a different reading pattern at each step.
4. **Teach one idea at a time in a fixed path.** The [CLI sequence][index] introduces
   inspection before deeper work; the [Python publisher/subscriber][pubsub] and
   [service/client][srvcli] then make the concepts executable. The lamp sequence
   keeps topics, services, publication, a reflex, movement and model work separate.
   There is no invented ROS node graph or Python service-server API in this kit.
5. **Reduce setup and carry state explicitly.** ROS’s [environment][env] and
   client-library pages expose the prerequisites that make examples reproducible.
   Here one venv and one current-library install replace workspace/build setup;
   `.venv/bin/python` avoids activation mistakes. Each file owns its connection,
   bounds waiting and closes it. We verify the copied blocks, not a separate
   implementation that merely resembles them.

## The other concepts we studied

- [Parameters][params] belong to nodes and can be saved; publishing a lamp topic
  does not imply persistent configuration. The tutorials do not invent a generic
  parameter API or change product defaults.
- [Actions][actions] distinguish admission, feedback, result and cancellation.
  Page 9 follows progress to a final answer, but explicitly says the current lamp
  helper does not cancel remote work when Python times out. A slow-service stub
  or unresolved event contract is a blocker, not an “accepted means done” result.
- [rqt console][logs] and [topic inspection][topics] make diagnosis part of learning.
  Mirror’s actual labels are used: connection state, Filter topics, Publish, Call
  a service, Camera and Sound. We do not claim a node-graph or log-severity UI.
- [Recording/playback][bag] selects streams and checks the recording before replay.
  Recording remains outside this first-release lesson path. Any later exercise
  needs a recording window; replay must not overwrite live sensor/actuator topics.
- [Launching nodes][launch] teaches repeatable startup. Here a compatible
  installed lamp build supports the kit through the app's **Connect SDK**:
  open the lamp → `</>` → **For developers → Connect SDK**, and turn it on.
  An authorized organizer can enable the same setting with
  `sudo lamp-setup kit on` on the lamp. Confirm that the bridge is ready in
  Mirror before the learner connects; ask the organizer if the installed
  build does not support this setup. Deployment and the generated reference are in the first release,
  but are not prerequisites for these lessons. Only the skills framework and
  simulator are **COMING LATER**; these lessons require a lamp.

## Reported difficulties, and our response

These are specific historical reports, not estimates of how many beginners have
trouble, and not claims that the cited ROS release still has the fault.

| Primary report | Reported problem | What we do here |
|---|---|---|
| [Documentation structure #2442](https://github.com/ros2/ros2_documentation/issues/2442), 2022 | Scattered and overlapping material made the route through the docs hard to follow. | One numbered map, prerequisite links and one next lesson. |
| [Bag lesson mismatch #3986](https://github.com/ros2/ros2_documentation/issues/3986), 2023 | A self-described newcomer saw no output because successive lessons used different topic names. Closed as not planned; this is the reporter’s account. | Test actual page blocks and exact handoffs; discover mic2/mic1 instead of assuming both exist. |
| [Python service example #4509](https://github.com/ros2/ros2_documentation/issues/4509), 2024, resolved via #4538 | A minimal waiting pattern could be copied into a callback context where it did not fit. | Explain blocking iteration; keep the reflex finite, and model requests separate from the sensor loop. Do not claim all synchronous calls deadlock. |
| [rqt_graph launch #1717](https://github.com/ros2/ros2/issues/1717), 2025, closed | The reported bare launch command failed on Ubuntu/Kilted. This is not an unresolved Jazzy claim. | Verify the exact install command and use the environment’s explicit Python path; distinguish Mac evidence from untested Linux setup. |

A blank rqt view, an echo command waiting for its first message, and disabled
service introspection also appear in the official tutorials. Our inference is
that expected idle states deserve explanation. It is not evidence that Mirror
has a reported defect.

[index]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools.html
[env]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Configuring-ROS2-Environment.html
[turtle]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Introducing-Turtlesim/Introducing-Turtlesim.html
[nodes]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Understanding-ROS2-Nodes/Understanding-ROS2-Nodes.html
[topics]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Understanding-ROS2-Topics/Understanding-ROS2-Topics.html
[services]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Understanding-ROS2-Services/Understanding-ROS2-Services.html
[params]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Understanding-ROS2-Parameters/Understanding-ROS2-Parameters.html
[actions]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Understanding-ROS2-Actions/Understanding-ROS2-Actions.html
[logs]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Using-Rqt-Console/Using-Rqt-Console.html
[launch]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Launching-Multiple-Nodes/Launching-Multiple-Nodes.html
[bag]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-CLI-Tools/Recording-And-Playing-Back-Data/Recording-And-Playing-Back-Data.html
[pubsub]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-Client-Libraries/Writing-A-Simple-Py-Publisher-And-Subscriber.html
[srvcli]: https://docs.ros.org/en/jazzy/Tutorials/Beginner-Client-Libraries/Writing-A-Simple-Py-Service-And-Client.html
