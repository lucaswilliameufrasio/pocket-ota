<?php

use App\Http\Controllers\AppController;
use App\Http\Controllers\ManifestController;
use App\Http\Controllers\ReleaseController;
use Illuminate\Support\Facades\Route;

// Clients read the manifest with no credentials: it is a public contract.
Route::get('/apps/{app}/manifest/{platform}', [ManifestController::class, 'show']);

// Public half of the signing key. Public by design: it is what the app pins.
Route::get('/signing-key', [ManifestController::class, 'signingKey']);

// Admin surface. The bearer token is enforced by the middleware below.
Route::middleware('ota.admin')->group(function () {
    Route::get('/apps', [AppController::class, 'index']);
    Route::post('/apps', [AppController::class, 'store']);

    Route::get('/releases', [ReleaseController::class, 'index']);
    Route::post('/releases', [ReleaseController::class, 'store']);
    // A rollback is a delete: the manifest always resolves the highest version,
    // so removing the bad row puts clients back on the previous one.
    Route::delete('/releases/{id}', [ReleaseController::class, 'destroy']);
});
