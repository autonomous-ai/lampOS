"""Keep old tool signatures discoverable. Never pretend an unrelated operation succeeded."""

from typing import Any

from mcp.server.fastmcp.exceptions import ToolError


def unavailable(piece: str):
    raise ToolError(f"not available on the kit yet — missing {piece}")


def register(server):
    def missing(piece):
        return server.tool(description=f"Not available on the kit yet. Needs {piece}.")

    @missing("a calibrated head target service")
    def robot_look(at: str | None = None, yaw: float | None = None, pitch: float | None = None):
        unavailable("calibrated head targets (body/gaze accepts only face observations)")

    @missing("an owned joint pose")
    def robot_joints(
        within_ms: int = 1000,
        pitch: float | None = None,
        roll: float | None = None,
        yaw: float | None = None,
        shoulder: float | None = None,
        elbow: float | None = None,
    ):
        unavailable("an owned joint pose with a deadline")

    @missing("a clip store")
    def robot_upload_sound(name: str, path: str):
        unavailable("a per-computer sound store")

    @missing("a clip store")
    def robot_sounds():
        unavailable("a per-computer sound store")

    @missing("a clip store")
    def robot_remove_sound(name: str):
        unavailable("a per-computer sound store")

    @missing("a speaker input stream")
    def robot_play_audio(wav_path: str):
        unavailable("a granted speaker input stream")

    @missing("private notes")
    def robot_notes_set(key: str, value: Any):
        unavailable("persistent per-computer notes")

    @missing("private notes")
    def robot_notes_get(key: str):
        unavailable("persistent per-computer notes")

    @missing("private notes")
    def robot_notes_list(prefix: str = ""):
        unavailable("persistent per-computer notes")

    @missing("private notes")
    def robot_notes_delete(key: str):
        unavailable("persistent per-computer notes")

    @missing("Store package installation")
    def robot_app_push(package: str):
        unavailable("Store app installation with grants (apps/deploy runs a kit program)")

    @missing("Store app inventory")
    def robot_apps():
        unavailable("Store app inventory (apps/list lists kit programs)")

    @missing("Store package removal")
    def robot_app_remove(name: str):
        unavailable("Store app removal with ownership checks")

    @missing("a caller-owned voice turn")
    def robot_start_turn(prompt: str | None = None, wait: bool = False):
        unavailable("caller-owned voice turn start")

    @missing("a caller-owned voice turn")
    def robot_end_turn():
        unavailable("caller-owned voice turn end")

    @missing("per-computer mute")
    def robot_set_listening(on: bool):
        unavailable("per-computer microphone mute")

    @missing("a hand follow controller")
    def robot_follow_hand(seconds: float = 10):
        unavailable("hand following with a bounded hold")

    @missing("a hand follow controller")
    def robot_follow_stop():
        unavailable("hand following with release")
