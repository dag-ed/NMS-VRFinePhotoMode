"""Run with the photo SDK Python and the extracted stock-effects pipeline."""
from hashlib import sha256
from io import StringIO
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET

from build_sized_photo_pipeline import clear_previous_scene, make_pipeline, sized_scene
import start_steam_photo as launcher
from vr_photo.photo_core import LAUNCH_RESOLUTION, Settings
from vr_photo.photo_scene import BASE_THUMBNAIL, resource_name


class SizedSceneTests(unittest.TestCase):
    source = (Path(__file__).resolve().parents[1] /
              "build/stock-effects-mod-186686/PIPELINES/PIPELINEDEFERREDVR.BIN").read_bytes()

    def test_authored_sizes_and_stage_indices(self):
        stock = ET.fromstring(self.source)
        for width, height in ((2560, 1440), (1440, 2560), (1537, 997)):
            scene = ET.fromstring(make_pipeline(self.source, width, height))
            stock_names = [s.get("id") for s in stock.iter("Stage")]
            self.assertEqual(stock_names, [s.get("id") for s in scene.iter("Stage")][:-1])
            for before, after in zip(stock.iter("RenderTarget"), scene.iter("RenderTarget"), strict=True):
                if "width" in before.attrib:
                    self.assertEqual(before.attrib, after.attrib)
                else:
                    self.assertEqual((after.get("width"), after.get("height")), (str(width), str(height)))
            self.assertFalse(list(scene.iter("UpdateFoveatedRendering")))
            for element in scene.iter():
                self.assertNotEqual(element.get("ShadingRate"), "Image")
                self.assertNotEqual(element.get("vrsImageAutoVR"), "true")
                self.assertNotEqual(element.get("conditionType"), "foveated")

    def test_shutter_depth_and_clouds_use_this_view(self):
        scene = ET.fromstring(make_pipeline(self.source, 2560, 1440))
        depth = scene.find(".//Stage[@id='MeshWaterDepthCopyFrontForVolumetrics']")
        # Evaluate all four combinations of water renderer and surface state.
        for deferred in (False, True):
            for surface in (False, True):
                active = [True]
                draws = []
                for cmd in depth:
                    if cmd.tag == "If":
                        active.append(deferred if cmd.get("id") == "WaterRenderer" else surface)
                    elif cmd.tag == "Else":
                        active[-1] = not active[-1]
                    elif cmd.tag == "EndIf":
                        active.pop()
                    elif cmd.tag == "DrawQuadMT" and all(active):
                        self.assertIsNone(cmd.get("compute"))
                        draws.append(cmd.get("context"))
                self.assertEqual(active, [True])
                self.assertEqual(draws, ["DEPTH_REV2LIN_WLESS" if deferred and surface else "DEPTH_REV2LIN",
                                         "DOWNSAMPLE_GBUFFERDEPTH"])
        clouds = scene.find(".//Stage[@id='CloudsForWorldsAsync']")
        self.assertFalse(any(c.get("frameIdx") == "prev" for c in clouds))
        self.assertFalse(clouds.findall("SwapTargets"))
        self.assertEqual(clouds[1].tag, "SyncGraphicsToCompute")
        self.assertEqual(clouds[-2].tag, "SyncComputeToGraphics")
        edges = []
        for c in clouds:
            if c.tag == "BeginTarget":
                target = c.get("target")
                inputs = {}
            elif c.tag == "BindBuffer":
                source = c.get("sourceRT")
                inputs[c.get("sampler")] = source
            elif c.get("context") == "CLOUDS_TEMPORAL":
                self.assertEqual(inputs, {"gBufferMap": "CLOUDS_DEPTH", "gBuffer1Map": "CLOUDS_COLOUR",
                                          "gBuffer2Map": "CLOUDS_COLOUR"})
                self.assertEqual(target, "CLOUDS_FINAL")
                edges.append(("resolve", target))
            elif c.get("context") in ("CLOUDS_BLUR_V", "CLOUDS_BLUR_H"):
                edges.append((source, target))
        self.assertEqual(edges, [("resolve", "CLOUDS_FINAL"), ("CLOUDS_FINAL", "CLOUDS_COLOUR"),
                                 ("CLOUDS_COLOUR", "CLOUDS_FINAL")])

    def test_cloud_exclusion_is_initialized_before_the_optional_water_pass(self):
        scene = ET.fromstring(make_pipeline(self.source, 2560, 1440))
        stages = {s.get("id"): s for s in scene.iter("Stage")}
        names = list(stages)
        self.assertLess(names.index("Attributes"), names.index("MeshWaterMask"))
        self.assertLess(names.index("MeshWaterMask"), names.index("CloudsForWorldsAsync"))
        desktop = ET.parse(Path(__file__).resolve().parents[1] /
                           "build/camera-parity-stock/pipelines/pipelinedeferred.bin")
        dry = list(desktop.find(".//Stage[@id='MeshWaterMask']"))
        start, = [i for i, c in enumerate(dry) if c.tag == "BeginTarget"
                  and c.attrib == {"target": "DEPTH_EXCLUSION_VOLUMES"}]
        self.assertEqual([(c.tag, c.attrib) for c in list(stages["Attributes"])[-4:]],
                         [(c.tag, c.attrib) for c in dry[start:start + 4]])
        original = ET.fromstring(self.source).find(".//Stage[@id='MeshWaterMask']")
        self.assertEqual([(c.tag, c.get("target"), c.get("context")) for c in original],
                         [(c.tag, c.get("target"), c.get("context")) for c in stages["MeshWaterMask"]])

    def test_normal_exit_and_interrupted_launch(self):
        with TemporaryDirectory() as tmp:
            folder = Path(tmp) / "MODS" / "Photo"
            (folder / "PIPELINES").mkdir(parents=True)
            source = folder / "PIPELINES/PIPELINEDEFERREDVR.BIN"
            source.write_bytes(self.source)
            dest = folder / resource_name(2560, 1440)
            with self.assertRaises(InterruptedError):
                with sized_scene(folder, SimpleNamespace(width=2560, height=1440)):
                    saved = dest.read_bytes()
                    thumb = ET.parse(folder / BASE_THUMBNAIL)
                    self.assertTrue(thumb.findall(".//RenderTarget[@width='640'][@height='360']"))
                    final = thumb.find(".//Stage[@id='Combine']")
                    self.assertTrue(final.findall("DrawQuadMT[@context='NMSPHOTO_VR']"))
                    self.assertEqual(len(final.findall("ClearTarget[@col_A='1.0']")), 3)
                    self.assertEqual(len(final.findall("ColourMask[@channels='RGB']")), 3)
                    raise InterruptedError()
            self.assertFalse(dest.exists())
            self.assertFalse((folder / BASE_THUMBNAIL).exists())
            dest.write_bytes(saved)
            clear_previous_scene(folder)
            self.assertFalse(dest.exists())
            dest.write_bytes(b"edited")
            with self.assertRaises(ValueError):
                clear_previous_scene(folder)
            self.assertEqual(dest.read_bytes(), b"edited")
            self.assertEqual(source.read_bytes(), self.source)

    def test_launcher_freezes_desktop_size_for_pipeline_and_injected_camera(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            game = root / "Binaries/NMS.exe"
            graphics = game.parent / "SETTINGS/TKGRAPHICSSETTINGS.MXML"
            graphics.parent.mkdir(parents=True)
            game.write_bytes(b"test game")
            settings = graphics.with_name("GCUSERSETTINGSDATA.MXML")
            settings.write_bytes(b'<Data><Property name="VRVignetteStrength" value="80.000000" /></Data>')
            graphics.write_bytes(b'<Data><Property name="ResolutionWidth" value="1537" />'
                                 b'<Property name="ResolutionHeight" value="997" /></Data>')
            mod = root / "mod"
            (mod / "logs").mkdir(parents=True)
            photo_config = mod / "photo_settings.json"
            photo_config.write_bytes((Path(__file__).with_name("vr_photo") / photo_config.name).read_bytes())
            data = root / "GAMEDATA"
            mods = data / "MODS"
            mods.mkdir(parents=True)
            stored = data / (launcher.STOCK_EFFECTS + ".completed")
            original = Path("PIPELINES/PIPELINEDEFERREDVR.BIN")
            (stored / original).parent.mkdir(parents=True)
            (stored / original).write_bytes(self.source)
            active = mods / launcher.STOCK_EFFECTS
            output = active / resource_name(1537, 997)

            def launch_game(_arguments, _log, profile, *, environment):
                self.assertEqual(profile, "--stock-effects")
                pipeline = ET.parse(output)
                self.assertTrue(pipeline.findall(".//RenderTarget[@width='1537'][@height='997']"))
                graphics.write_bytes(b'<Data><Property name="ResolutionWidth" value="2560" />'
                                     b'<Property name="ResolutionHeight" value="1440" /></Data>')
                injected = Settings(photo_config, game, launch_resolution=environment[LAUNCH_RESOLUTION])
                self.assertEqual((injected.width, injected.height), (1537, 997))
                return 0

            digest = sha256(game.read_bytes()).hexdigest()
            log = StringIO()
            with (patch.object(launcher, "GAME", game), patch.object(launcher, "MOD", mod),
                  patch("psutil.process_iter", return_value=[]),
                  patch.dict(launcher.STOCK_RENDERERS, {digest: SimpleNamespace(sized_scene=True)}),
                  patch.object(launcher, "trial_assets", return_value={original: sha256(self.source).hexdigest()}),
                  patch.object(launcher, "launch_game", side_effect=launch_game)):
                self.assertEqual(launcher.launch([str(game), "-HmdEnable", "1"], log), 0)
            self.assertIn("Photo resolution: 1537x997 (desktop)", log.getvalue())
            self.assertFalse(active.exists())
            self.assertEqual((stored / original).read_bytes(), self.source)


if __name__ == "__main__":
    unittest.main()
