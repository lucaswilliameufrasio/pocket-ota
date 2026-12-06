<?php

namespace App\Http\Controllers;

use App\Models\AppEntry;
use Illuminate\Http\JsonResponse;
use Illuminate\Http\Request;

class AppController extends Controller
{
    public function index(): JsonResponse
    {
        return response()->json([
            'data' => AppEntry::query()->orderBy('slug')->get()->map(fn (AppEntry $app) => $this->present($app)),
        ]);
    }

    public function store(Request $request): JsonResponse
    {
        $data = $request->validate([
            'slug' => ['required', 'string', 'max:64', 'regex:/^[a-z0-9-]+$/', 'unique:apps,slug'],
            'name' => ['required', 'string', 'max:80'],
            'platforms' => ['required', 'array', 'min:1'],
            'platforms.*' => ['string', 'in:ios,android'],
            'channels' => ['required', 'array', 'min:1'],
            'channels.*' => ['string', 'max:32', 'regex:/^[a-z0-9-]+$/'],
        ]);

        $app = AppEntry::query()->create([
            'slug' => $data['slug'],
            'name' => $data['name'],
            'platforms' => array_values(array_unique($data['platforms'])),
            'channels' => array_values(array_unique($data['channels'])),
        ]);

        return response()->json(['data' => $this->present($app)], 201);
    }

    private function present(AppEntry $app): array
    {
        return [
            'id' => $app->id,
            'slug' => $app->slug,
            'name' => $app->name,
            'platforms' => $app->platforms,
            'channels' => $app->channels,
            'createdAt' => $app->created_at?->toIso8601ZuluString(),
        ];
    }
}
